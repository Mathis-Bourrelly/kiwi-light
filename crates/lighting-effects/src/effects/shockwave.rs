use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// A single hit that blasts outward from a point, bounces off the ends of the
/// rig, and dies away — then does it again.
///
/// `circle` runs rings forever at a steady rate; this is one impact with an
/// energy budget. The front is bright, what trails it is *darker* than the
/// background, and both fade together, which is what makes it read as a blast
/// rather than as a passing band.
pub struct Shockwave {
    pub color: Pixel,
    pub background: Pixel,
    /// Where the hit lands, in [0.0, 1.0] across the rig.
    pub origin: f32,
    /// How fast the front travels, in rig-lengths per second.
    pub speed: f32,
    /// Thickness of the front, as a fraction of the rig.
    pub width: f32,
    /// How quickly the blast spends itself, in decays per second.
    pub decay: f32,
    /// How dark the trough behind the front goes, in [0.0, 1.0]. This is the
    /// part that sells the punch: the rig is pushed *below* its background
    /// before it recovers.
    pub compression: f32,
    /// How many times the front bounces off the ends before it is dropped.
    pub bounces: usize,
    /// Seconds between hits. The blast repeats on this beat.
    pub period: f32,
    pub intensity: f32,
}

impl Effect for Shockwave {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let period = self.period.max(0.01);
        let age = (ctx.time_seconds as f32).rem_euclid(period);
        let front = age * self.speed;
        let width = self.width.max(1e-4);
        let energy = (-age * self.decay).exp();

        for i in 0..frame.len() {
            let position = ctx.position(i);
            let direct = (position - self.origin).abs();

            // A bounce is the same front arriving by a longer route. Off the
            // near end it travels `origin + position`; off the far end,
            // `(1 - origin) + (1 - position)`; a second bounce adds a full
            // length on top. Treating reflections as extra path lengths keeps
            // this to one front with no bookkeeping.
            let mut nearest = (direct - front).abs();
            if self.bounces >= 1 {
                for path in [self.origin + position, (1.0 - self.origin) + (1.0 - position)] {
                    nearest = nearest.min((path - front).abs());
                }
            }
            if self.bounces >= 2 {
                for path in [(1.0 - self.origin) + 1.0 + position, self.origin + 1.0 + (1.0 - position)] {
                    nearest = nearest.min((path - front).abs());
                }
            }

            let crest = (1.0 - nearest / width).max(0.0);
            // Behind the front, within one more width, the rig is pushed down.
            let behind = ((nearest / width) - 1.0).clamp(0.0, 1.0);
            let trough = if front > direct { (1.0 - behind) * self.compression.clamp(0.0, 1.0) } else { 0.0 };

            let color = if crest > 0.0 {
                lerp_pixel(self.background, self.color, crest * energy)
            } else {
                scale_pixel(self.background, 1.0 - trough * energy)
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "shockwave",
            "color": self.color,
            "background": self.background,
            "origin": self.origin,
            "speed": self.speed,
            "width": self.width,
            "decay": self.decay,
            "compression": self.compression,
            "bounces": self.bounces,
            "period": self.period,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 41, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn shockwave() -> Shockwave {
        Shockwave {
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::new(0, 20, 60, 0),
            origin: 0.5,
            speed: 1.0,
            width: 0.08,
            decay: 1.5,
            compression: 0.0,
            bounces: 0,
            period: 3.0,
            intensity: 1.0,
        }
    }

    fn brightest(frame: &Frame) -> usize {
        (0..frame.len()).max_by_key(|i| frame.get(*i).unwrap().r).unwrap()
    }

    #[test]
    fn the_hit_starts_at_the_origin() {
        let mut effect = shockwave();
        effect.origin = 0.25;
        let mut frame = Frame::black(41);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(brightest(&frame), 10, "a quarter along a 41-pixel rig");
    }

    #[test]
    fn the_front_travels_outward() {
        let mut effect = shockwave();
        let mut frame = Frame::black(41);
        effect.render(&ctx_at(0.25), &mut frame);
        // Symmetric about the middle: both fronts are a quarter rig out.
        // Symmetric about the middle, so both fronts sit a quarter rig out.
        assert_eq!(brightest(&frame), 30);
        assert!(
            frame.get(30).unwrap().r > frame.get(20).unwrap().r + 100,
            "the front should be far brighter than the spent origin"
        );
    }

    #[test]
    fn the_blast_spends_itself() {
        let mut effect = shockwave();
        let mut early = Frame::black(41);
        let mut late = Frame::black(41);
        effect.render(&ctx_at(0.1), &mut early);
        effect.render(&ctx_at(0.45), &mut late);

        let peak = |f: &Frame| f.iter().map(|p| p.r).max().unwrap();
        assert!(peak(&late) < peak(&early));
    }

    #[test]
    fn compression_pushes_the_rig_below_its_background() {
        let mut plain = shockwave();
        let mut punchy = shockwave();
        punchy.compression = 1.0;

        let mut plain_frame = Frame::black(41);
        let mut punchy_frame = Frame::black(41);
        plain.render(&ctx_at(0.25), &mut plain_frame);
        punchy.render(&ctx_at(0.25), &mut punchy_frame);

        // Just inside the front, where the trough sits.
        assert!(punchy_frame.get(25).unwrap().b < plain_frame.get(25).unwrap().b);
    }

    #[test]
    fn it_hits_again_on_the_next_period() {
        let mut effect = shockwave();
        let mut first = Frame::black(41);
        let mut second = Frame::black(41);
        effect.render(&ctx_at(0.0), &mut first);
        effect.render(&ctx_at(3.0), &mut second);
        assert_eq!(first, second);
    }

    #[test]
    fn a_bounce_brings_the_front_back() {
        let mut flat = shockwave();
        let mut bouncing = shockwave();
        bouncing.bounces = 2;
        bouncing.decay = 0.2;
        flat.decay = 0.2;

        let mut flat_frame = Frame::black(41);
        let mut bouncing_frame = Frame::black(41);
        // Past the point where the front has left the rig entirely.
        flat.render(&ctx_at(0.9), &mut flat_frame);
        bouncing.render(&ctx_at(0.9), &mut bouncing_frame);

        let peak = |f: &Frame| f.iter().map(|p| p.r).max().unwrap();
        assert!(peak(&bouncing_frame) > peak(&flat_frame), "the reflected front should still be lighting the rig");
    }
}
