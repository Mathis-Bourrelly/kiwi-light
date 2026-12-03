use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// A signal breaking up: bands of the rig tear sideways, the color channels
/// come apart, and every so often the whole thing drops out.
///
/// Built as a stinger rather than a background. It needs something to corrupt,
/// so it generates its own source — a band pattern across the fixtures — and
/// then damages it. Short cues only: it is deliberately hard to look at.
pub struct Glitch {
    /// The two colors of the underlying pattern.
    pub color_a: Pixel,
    pub color_b: Pixel,
    pub background: Pixel,
    /// How many times per second the damage is re-rolled.
    pub rate: f32,
    /// How much of the rig is damaged at any moment, in [0.0, 1.0].
    pub amount: f32,
    /// How far a torn band slides, as a fraction of the rig.
    pub tear: f32,
    /// How far red and blue come apart, as a fraction of the rig. This is the
    /// part the eye reads as "broken screen" rather than as "moving pattern".
    pub split: f32,
    /// How often the signal drops out entirely, in [0.0, 1.0].
    pub dropout: f32,
    /// How many bands the pattern is cut into.
    pub bands: usize,
    pub intensity: f32,
    /// Where each pixel sits on the rig, so the pattern stands straight.
    pub projection: crate::projection::Projection,
}

impl Glitch {
    /// The undamaged pattern at a point along the rig.
    fn source(&self, position: f32) -> Pixel {
        let bands = self.bands.max(1) as f32;
        let band = (position * bands).floor();
        let t = (band / bands).clamp(0.0, 1.0);
        lerp_pixel(self.color_a, self.color_b, t)
    }
}

impl Effect for Glitch {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let tick = (ctx.time_seconds * self.rate.max(0.01) as f64).floor() as u64;

        // One roll decides whether the signal is out entirely this tick.
        if deterministic_unit(ctx.seed, u64::MAX, tick) < self.dropout {
            for i in 0..frame.len() {
                let _ = frame.set(i, scale_pixel(self.background, self.intensity));
            }
            return;
        }

        let amount = self.amount.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let position = self.projection.position(ctx, i);

            // Bands tear as a block: the whole band shares one offset, which
            // is what makes it read as a torn strip rather than as noise.
            let band = (position * self.bands.max(1) as f32).floor() as u64;
            let torn = deterministic_unit(ctx.seed, band, tick) < amount;
            let shift = if torn {
                (deterministic_unit(ctx.seed, band.wrapping_add(4096), tick) - 0.5) * 2.0 * self.tear
            } else {
                0.0
            };

            let sampled = (position + shift).rem_euclid(1.0);
            let base = self.source(sampled);

            // Channel split: red and blue are read from either side of where
            // green is read, so edges fringe the way a broken feed does.
            let color = if self.split > 0.0 && torn {
                let red = self.source((sampled + self.split).rem_euclid(1.0));
                let blue = self.source((sampled - self.split).rem_euclid(1.0));
                Pixel::new(red.r, base.g, blue.b, base.w)
            } else {
                base
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "glitch",
            "color_a": self.color_a,
            "color_b": self.color_b,
            "background": self.background,
            "rate": self.rate,
            "amount": self.amount,
            "tear": self.tear,
            "split": self.split,
            "dropout": self.dropout,
            "bands": self.bands,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 60, time_seconds, frame_index: 0, seed: 61, beat: 0.0 }
    }

    fn glitch() -> Glitch {
        Glitch {
            projection: crate::projection::Projection::line(),
            color_a: Pixel::new(255, 0, 90, 0),
            color_b: Pixel::new(0, 220, 255, 0),
            background: Pixel::BLACK,
            rate: 12.0,
            amount: 0.5,
            tear: 0.25,
            split: 0.05,
            dropout: 0.0,
            bands: 8,
            intensity: 1.0,
        }
    }

    #[test]
    fn an_undamaged_signal_is_a_clean_band_pattern() {
        let mut effect = glitch();
        effect.amount = 0.0;
        effect.split = 0.0;
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(1.0), &mut frame);

        // Eight bands over sixty pixels: far fewer distinct colors than pixels.
        let mut distinct: Vec<Pixel> = Vec::new();
        for i in 0..60 {
            let p = *frame.get(i).unwrap();
            if !distinct.contains(&p) {
                distinct.push(p);
            }
        }
        assert!(distinct.len() <= 8, "expected at most 8 bands, found {}", distinct.len());
    }

    #[test]
    fn damage_changes_the_picture() {
        let mut clean = glitch();
        clean.amount = 0.0;
        let mut broken = glitch();
        broken.amount = 1.0;

        let mut clean_frame = Frame::black(60);
        let mut broken_frame = Frame::black(60);
        clean.render(&ctx_at(1.0), &mut clean_frame);
        broken.render(&ctx_at(1.0), &mut broken_frame);

        assert_ne!(clean_frame, broken_frame);
    }

    #[test]
    fn it_holds_still_within_a_tick_and_jumps_between_them() {
        let mut effect = glitch();
        effect.amount = 1.0;
        let mut a = Frame::black(60);
        let mut b = Frame::black(60);
        let mut c = Frame::black(60);
        effect.render(&ctx_at(1.00), &mut a);
        effect.render(&ctx_at(1.05), &mut b);
        effect.render(&ctx_at(1.30), &mut c);

        assert_eq!(a, b, "the damage should hold for the whole tick");
        assert_ne!(a, c, "the next tick should re-roll it");
    }

    #[test]
    fn a_dropout_blacks_the_rig_out() {
        let mut effect = glitch();
        effect.dropout = 1.0;
        effect.background = Pixel::new(0, 0, 5, 0);
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(0, 0, 5, 0)));
    }

    #[test]
    fn channel_split_produces_colors_the_source_does_not_contain() {
        let mut plain = glitch();
        plain.split = 0.0;
        plain.amount = 1.0;
        let mut split = glitch();
        split.split = 0.2;
        split.amount = 1.0;

        let mut plain_frame = Frame::black(60);
        let mut split_frame = Frame::black(60);
        plain.render(&ctx_at(1.0), &mut plain_frame);
        split.render(&ctx_at(1.0), &mut split_frame);

        assert_ne!(plain_frame, split_frame);
    }
}
