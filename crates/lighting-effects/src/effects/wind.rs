use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Gusts that wander back and forth across the rig, swelling and dropping as
/// they go.
///
/// The wandering is the point. A band travelling steadily in one direction and
/// wrapping is what `wave` already does; a gust reverses when it feels like it,
/// so its position comes from smooth noise rather than from a clock. Its
/// distance is measured straight rather than wrapped, so a gust near one end
/// never bleeds around onto the other.
pub struct Wind {
    pub color: Pixel,
    pub background: Pixel,
    /// How fast the gust wanders. Higher is more restless, not more directional.
    pub speed: f32,
    pub width: f32,
    /// How far it strays from the middle of the rig, in [0.0, 1.0]. 0 pins it
    /// to the center, 1 lets it reach either end.
    pub sway: f32,
    /// How strongly gusts vary the brightness, in [0.0, 1.0].
    pub gustiness: f32,
    /// How often gusts arrive, in gusts per second.
    pub gust_rate: f32,
    /// How many gusts blow at once. Each gets its own noise lanes, so they
    /// wander and swell independently and cross over one another.
    pub count: usize,
    pub intensity: f32,
    /// Where each pixel sits on the rig, so the pattern stands straight.
    pub projection: crate::projection::Projection,
}

impl Effect for Wind {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let time = ctx.time_seconds as f32;
        let sway = self.sway.clamp(0.0, 1.0);
        let gustiness = self.gustiness.clamp(0.0, 1.0);
        let width = self.width.max(1e-4);
        let count = self.count.max(1);

        // Each gust gets two noise lanes of its own: one to wander on, one to
        // swell on. Separate lanes are what keeps them independent — sharing
        // one would march them across the rig in lockstep, which is the very
        // thing that made a single gust read as a `wave`.
        let gusts: Vec<(f32, f32)> = (0..count as u64)
            .map(|gust| {
                let wander = value_noise_1d(ctx.seed, gust * 2, time * self.speed);
                let band = 0.5 + (wander - 0.5) * sway;
                let swell = value_noise_1d(ctx.seed, gust * 2 + 1, time * self.gust_rate);
                (band, 1.0 - gustiness + gustiness * swell)
            })
            .collect();

        for i in 0..frame.len() {
            let position = self.projection.position(ctx, i);
            // Gusts add where they cross, the way two real beams of light do,
            // so an overlap flares instead of one simply hiding the other.
            let mut brightness = 0.0f32;
            for (band, strength) in &gusts {
                let falloff = (1.0 - (position - band).abs() / width).max(0.0);
                brightness += falloff * strength;
            }

            let color = lerp_pixel(self.background, self.color, brightness.min(1.0));
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "wind",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "width": self.width,
            "sway": self.sway,
            "gustiness": self.gustiness,
            "gust_rate": self.gust_rate,
            "count": self.count,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 41, time_seconds, frame_index: 0, seed: 13, beat: 0.0 }
    }

    fn wind() -> Wind {
        Wind {
            projection: crate::projection::Projection::line(),
            color: Pixel::new(220, 230, 210, 0),
            background: Pixel::BLACK,
            speed: 0.4,
            width: 0.3,
            sway: 0.8,
            gustiness: 0.0,
            gust_rate: 0.4,
            count: 1,
            intensity: 1.0,
        }
    }

    /// Centre of mass of the lit band, in pixels — steadier than the single
    /// brightest pixel when the band straddles two of them.
    fn band_center(frame: &Frame) -> f32 {
        let mut weight = 0.0;
        let mut total = 0.0;
        for i in 0..frame.len() {
            let value = frame.get(i).unwrap().r as f32;
            weight += value * i as f32;
            total += value;
        }
        if total == 0.0 {
            return f32::NAN;
        }
        weight / total
    }

    fn centers_over_time(effect: &mut Wind, samples: usize) -> Vec<f32> {
        (0..samples)
            .map(|step| {
                let mut frame = Frame::black(41);
                effect.render(&ctx_at(step as f64 * 0.5), &mut frame);
                band_center(&frame)
            })
            .collect()
    }

    #[test]
    fn the_gust_travels_in_both_directions() {
        // The whole difference from `wave`: it must reverse, not only advance.
        let mut effect = wind();
        let centers = centers_over_time(&mut effect, 40);

        let went_right = centers.windows(2).any(|pair| pair[1] > pair[0] + 0.05);
        let went_left = centers.windows(2).any(|pair| pair[1] < pair[0] - 0.05);
        assert!(went_right && went_left, "expected the gust to reverse, got {centers:?}");
    }

    #[test]
    fn it_never_jumps_from_one_end_to_the_other() {
        // A wrapping band teleports across the rig when it passes the end.
        // This one drifts, so successive positions stay close together.
        let mut effect = wind();
        let centers = centers_over_time(&mut effect, 40);
        for pair in centers.windows(2) {
            assert!((pair[1] - pair[0]).abs() < 12.0, "the gust jumped: {} -> {}", pair[0], pair[1]);
        }
    }

    #[test]
    fn no_sway_pins_the_gust_to_the_middle() {
        let mut effect = wind();
        effect.sway = 0.0;
        for step in 0..8 {
            let mut frame = Frame::black(41);
            effect.render(&ctx_at(step as f64), &mut frame);
            assert!((band_center(&frame) - 20.0).abs() < 0.5, "the gust drifted off center");
        }
    }

    #[test]
    fn a_still_gust_renders_the_same_frame_every_time() {
        let mut effect = wind();
        effect.sway = 0.0;
        effect.gustiness = 0.0;
        let mut early = Frame::black(41);
        let mut late = Frame::black(41);
        effect.render(&ctx_at(0.0), &mut early);
        effect.render(&ctx_at(9.0), &mut late);
        assert_eq!(early, late);
    }

    #[test]
    fn gustiness_varies_the_brightness_without_moving_the_gust() {
        let mut effect = wind();
        effect.sway = 0.0;
        effect.gustiness = 1.0;

        let brightness = |effect: &mut Wind, t: f64| {
            let mut frame = Frame::black(41);
            effect.render(&ctx_at(t), &mut frame);
            frame.iter().map(|p| p.r as u32).sum::<u32>()
        };

        assert_ne!(brightness(&mut effect, 0.0), brightness(&mut effect, 4.0));
    }

    #[test]
    fn the_background_fills_everywhere_the_gust_is_not() {
        let mut effect = wind();
        effect.sway = 0.0;
        effect.width = 0.05;
        effect.background = Pixel::new(0, 0, 20, 0);
        let mut frame = Frame::black(41);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 20, 0));
    }
    #[test]
    fn several_gusts_wander_separately() {
        // Each gust runs on its own noise lanes, so adding one changes the
        // picture rather than doubling the brightness of the same band.
        let mut single = wind();
        single.width = 0.06;
        let mut several = wind();
        several.width = 0.06;
        several.count = 3;

        let mut single_frame = Frame::black(41);
        let mut several_frame = Frame::black(41);
        single.render(&ctx_at(3.0), &mut single_frame);
        several.render(&ctx_at(3.0), &mut several_frame);

        let lit = |f: &Frame| f.iter().filter(|p| p.r > 0).count();
        assert!(
            lit(&several_frame) > lit(&single_frame),
            "three gusts should cover more of the rig than one: {} vs {}",
            lit(&several_frame),
            lit(&single_frame)
        );
    }

    #[test]
    fn separate_gusts_sit_in_separate_places() {
        let mut effect = wind();
        effect.width = 0.04;
        effect.count = 3;
        let mut frame = Frame::black(41);
        effect.render(&ctx_at(3.0), &mut frame);

        // Count runs of lit pixels: independent gusts leave gaps between them.
        let mut clusters = 0;
        let mut inside = false;
        for i in 0..41 {
            let lit = frame.get(i).unwrap().r > 0;
            if lit && !inside {
                clusters += 1;
            }
            inside = lit;
        }
        assert!(clusters >= 2, "expected the gusts to be in different places, found {clusters} cluster(s)");
    }

    #[test]
    fn crossing_gusts_add_up_instead_of_hiding_each_other() {
        // With no sway every gust pins to the middle, which is the clearest
        // case of a crossing. Sample the shoulder of the band rather than its
        // peak: at the peak a single gust is already at full, so the sum has
        // nowhere left to go and the clamp hides the flare.
        let mut single = wind();
        single.sway = 0.0;
        single.color = Pixel::new(100, 100, 100, 0);
        let mut crossing = wind();
        crossing.sway = 0.0;
        crossing.color = Pixel::new(100, 100, 100, 0);
        crossing.count = 2;

        let mut single_frame = Frame::black(41);
        let mut crossing_frame = Frame::black(41);
        single.render(&ctx_at(1.0), &mut single_frame);
        crossing.render(&ctx_at(1.0), &mut crossing_frame);

        let shoulder = 26; // half a band-width off center
        assert!(
            crossing_frame.get(shoulder).unwrap().r > single_frame.get(shoulder).unwrap().r,
            "two gusts on the same spot should add: {} vs {}",
            crossing_frame.get(shoulder).unwrap().r,
            single_frame.get(shoulder).unwrap().r
        );
    }

    #[test]
    fn a_count_of_zero_still_blows_one_gust() {
        let mut effect = wind();
        effect.count = 0;
        let mut frame = Frame::black(41);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().any(|p| p.r > 0), "count 0 should fall back to a single gust, not to darkness");
    }
}
