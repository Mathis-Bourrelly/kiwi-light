use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// A ring that expands from the center out to both edges, then loops (docs
/// section 14).
///
/// A negative `speed` runs it inward instead, which is exactly what the old
/// `outside_in` effect was — `(-s·t).rem_euclid(1.0)` equals `1 - (s·t).rem_euclid(1.0)`,
/// which was that effect's entire body. `outside_in` still loads and builds
/// this with the speed negated.
pub struct CenterOut {
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    pub width: f32,
    /// Softness of the ring's edge, in [0.0, 1.0]: 0 is a hard-edged band,
    /// 1 fades all the way across `width`.
    pub softness: f32,
    pub intensity: f32,
}

impl Effect for CenterOut {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let phase = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let width = self.width.max(1e-4);
        let softness = self.softness.clamp(0.0, 1.0);
        // The hard core shrinks as softness grows, so the ring keeps its
        // overall footprint instead of getting wider as it gets softer.
        let core = width * (1.0 - softness);

        for i in 0..frame.len() {
            let distance_from_center = (ctx.position(i) - 0.5).abs() * 2.0;
            let distance = (distance_from_center - phase).abs();

            let brightness = if distance <= core {
                1.0
            } else if softness > 0.0 {
                (1.0 - (distance - core) / (width - core)).max(0.0)
            } else {
                0.0
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "center_out",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "width": self.width,
            "softness": self.softness,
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

    fn center_out(speed: f32) -> CenterOut {
        CenterOut {
            color: Pixel::new(255, 255, 255, 0),
            background: Pixel::BLACK,
            speed,
            width: 0.1,
            softness: 1.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_ring_starts_at_the_center() {
        let mut effect = center_out(0.5);
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(frame.get(5).unwrap().r, 255, "middle pixel should be lit at t=0");
        assert_eq!(frame.get(0).unwrap().r, 0);
    }

    #[test]
    fn a_negative_speed_reproduces_the_old_outside_in_effect() {
        // outside_in's body was `target = 1.0 - phase`; this is the proof that
        // dropping it for a negated speed loses nothing.
        let mut inward = center_out(-0.5);
        let mut frame = Frame::black(11);
        inward.render(&ctx_at(0.4), &mut frame);

        let phase = (0.4f32 * 0.5).rem_euclid(1.0);
        let expected_target = 1.0 - phase;
        let mut brightest = (0, 0u8);
        for i in 0..11 {
            let value = frame.get(i).unwrap().r;
            if value > brightest.1 {
                brightest = (i, value);
            }
        }
        let brightest_distance = ((brightest.0 as f32 / 10.0) - 0.5).abs() * 2.0;
        assert!(
            (brightest_distance - expected_target).abs() < 0.15,
            "brightest pixel at distance {brightest_distance} should track the inward target {expected_target}"
        );
    }

    #[test]
    fn a_hard_edge_has_no_partial_brightness() {
        let mut effect = center_out(0.5);
        effect.softness = 0.0;
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(0.3), &mut frame);
        for i in 0..11 {
            let value = frame.get(i).unwrap().r;
            assert!(value == 0 || value == 255, "pixel {i} was mid-brightness ({value}) with softness 0");
        }
    }

    #[test]
    fn the_background_fills_everywhere_the_ring_is_not() {
        let mut effect = center_out(0.5);
        effect.background = Pixel::new(0, 0, 40, 0);
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 40, 0));
    }
}
