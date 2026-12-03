use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// A head that sweeps to one end, turns around, and sweeps back — the classic
/// scanner.
///
/// Every other travelling effect here (`wave`, `chase`, `comet`) wraps: it
/// leaves one end and reappears at the other, which on a wide rig reads as a
/// jump. This one reverses instead, so the motion is continuous, and its
/// distance is measured straight rather than wrapped — a tail near the end of
/// the rig stays put instead of bleeding around to the far side.
pub struct Bounce {
    pub color: Pixel,
    pub background: Pixel,
    /// Full round trips per second.
    pub speed: f32,
    /// Width of the fully-lit head, as a fraction of the rig.
    pub width: f32,
    /// Extra falloff beyond `width`, as a fraction of the rig.
    pub tail: f32,
    pub intensity: f32,
    /// 0 sweeps at an even pace; 1 slows into each end and pushes off again,
    /// so on the beat the head lands and bounces.
    pub ease: f32,
}

impl Effect for Bounce {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        // A triangle over one cycle: 0 -> 1 -> 0, which is the turn-around.
        let phase = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let linear = 1.0 - (2.0 * phase - 1.0).abs();
        let smooth = linear * linear * (3.0 - 2.0 * linear);
        let ease = self.ease.clamp(0.0, 1.0);
        let head = linear + (smooth - linear) * ease;
        let half_width = self.width.max(0.0) / 2.0;

        for i in 0..frame.len() {
            let distance = (ctx.position(i) - head).abs();

            let brightness = if distance <= half_width {
                1.0
            } else if self.tail > 0.0 {
                (1.0 - (distance - half_width) / self.tail).max(0.0)
            } else {
                0.0
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "bounce",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "width": self.width,
            "tail": self.tail,
            "intensity": self.intensity,
            "ease": self.ease,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 21, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn bounce() -> Bounce {
        Bounce {
            color: Pixel::new(255, 0, 0, 0),
            background: Pixel::BLACK,
            speed: 1.0,
            // Narrow enough that exactly one pixel sits inside the lit core,
            // so the brightest pixel is unambiguous at the turn-arounds.
            width: 0.02,
            tail: 0.1,
            intensity: 1.0,
            ease: 0.0,
        }
    }

    /// The *first* brightest pixel: at a turn-around the head sits on a pixel
    /// while its neighbour is still inside the fully-lit width, and
    /// `max_by_key` would return the later of the two.
    fn brightest_index(frame: &Frame) -> usize {
        let peak = (0..frame.len()).map(|i| frame.get(i).unwrap().r).max().unwrap();
        (0..frame.len()).find(|i| frame.get(*i).unwrap().r == peak).unwrap()
    }

    #[test]
    fn the_head_reaches_the_far_end_at_half_a_cycle() {
        let mut effect = bounce();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.5), &mut frame);
        assert_eq!(brightest_index(&frame), 20);
    }

    #[test]
    fn the_head_returns_to_the_start_at_the_end_of_a_cycle() {
        let mut effect = bounce();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(brightest_index(&frame), 0);
    }

    #[test]
    fn the_tail_does_not_wrap_around_to_the_far_end() {
        // The whole point of not being `wave`: at the turn-around the trail
        // must stay on this end of the rig.
        let mut effect = bounce();
        effect.tail = 0.3;
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(frame.get(20).unwrap().r, 0, "far end should stay dark while the head sits at the near end");
    }

    #[test]
    fn it_sweeps_both_ways_rather_than_repeating_one_direction() {
        let mut effect = bounce();
        let mut early = Frame::black(21);
        let mut late = Frame::black(21);
        effect.render(&ctx_at(0.25), &mut early);
        effect.render(&ctx_at(0.75), &mut late);
        // Same position on the way out and the way back.
        assert_eq!(brightest_index(&early), brightest_index(&late));
    }
}
