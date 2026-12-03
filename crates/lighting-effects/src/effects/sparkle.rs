use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel, shift_hue};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// How many ticks back a decaying sparkle is still worth considering. Past
/// this, `exp(-age * decay)` is below one 8-bit step for any usable decay.
const LOOKBACK_TICKS: u64 = 8;

/// Random individual pixels twinkling on and off.
pub struct Sparkle {
    pub color: Pixel,
    /// What the unlit pixels show.
    pub background: Pixel,
    /// Fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    /// How many times per second the sparkles reshuffle. This used to be fixed
    /// at 20 — fine for glitter, far too fast for a slow starfield.
    pub speed: f32,
    /// How quickly each sparkle fades, in decays per second. 0 keeps the
    /// original hard blink.
    pub decay: f32,
    /// How far each sparkle's hue strays from `color`, in [0.0, 1.0] of the
    /// color wheel. 0 is monochrome; 1 turns this into confetti.
    pub hue_spread: f32,
    pub intensity: f32,
}

impl Effect for Sparkle {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let rate = self.speed.abs().max(0.01) as f64;
        let current_tick = (ctx.time_seconds * rate).floor() as u64;

        for i in 0..frame.len() {
            let lane = i as u64;
            let mut best: Option<(f32, u64)> = None;

            let lookback = if self.decay > 0.0 { LOOKBACK_TICKS.min(current_tick) } else { 0 };
            for back in 0..=lookback {
                let tick = current_tick - back;
                if deterministic_unit(ctx.seed, lane, tick) >= self.density {
                    continue;
                }

                // Each sparkle has its own peak brightness, then fades by age.
                let peak = deterministic_unit(ctx.seed, lane, tick.wrapping_add(1));
                let brightness = if self.decay > 0.0 {
                    let age = (ctx.time_seconds - tick as f64 / rate) as f32;
                    peak * (-age * self.decay).exp()
                } else {
                    peak
                };

                if best.map_or(true, |(current, _)| brightness > current) {
                    best = Some((brightness, tick));
                }
            }

            let color = match best {
                Some((brightness, tick)) => {
                    let tint = if self.hue_spread > 0.0 {
                        let roll = deterministic_unit(ctx.seed, lane, tick.wrapping_add(2)) - 0.5;
                        shift_hue(self.color, roll * self.hue_spread)
                    } else {
                        self.color
                    };
                    lerp_pixel(self.background, tint, brightness)
                }
                None => self.background,
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "sparkle",
            "color": self.color,
            "background": self.background,
            "density": self.density,
            "speed": self.speed,
            "decay": self.decay,
            "hue_spread": self.hue_spread,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 200, time_seconds, frame_index: 0, seed: 11, beat: 0.0 }
    }

    fn sparkle() -> Sparkle {
        Sparkle {
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            density: 0.15,
            speed: 20.0,
            decay: 0.0,
            hue_spread: 0.0,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    #[test]
    fn roughly_density_of_the_pixels_are_lit() {
        let mut effect = sparkle();
        let mut frame = Frame::black(200);
        effect.render(&ctx_at(1.0), &mut frame);
        let lit = lit_count(&frame);
        assert!((10..=60).contains(&lit), "expected roughly 15% of 200 pixels, got {lit}");
    }

    #[test]
    fn a_zero_density_lights_nothing() {
        let mut effect = sparkle();
        effect.density = 0.0;
        let mut frame = Frame::black(200);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(lit_count(&frame), 0);
    }

    #[test]
    fn decay_leaves_more_pixels_glowing_than_a_hard_blink() {
        let mut blinking = sparkle();
        let mut fading = sparkle();
        fading.decay = 3.0;

        let mut blink_frame = Frame::black(200);
        let mut fade_frame = Frame::black(200);
        blinking.render(&ctx_at(1.0), &mut blink_frame);
        fading.render(&ctx_at(1.0), &mut fade_frame);

        assert!(
            lit_count(&fade_frame) > lit_count(&blink_frame),
            "fading {} should outnumber blinking {}",
            lit_count(&fade_frame),
            lit_count(&blink_frame)
        );
    }

    #[test]
    fn speed_controls_how_often_the_pattern_changes() {
        // Two instants inside one slow tick must be identical; the same two
        // instants at a fast rate must not be.
        let mut slow = sparkle();
        slow.speed = 1.0;
        let mut slow_a = Frame::black(200);
        let mut slow_b = Frame::black(200);
        slow.render(&ctx_at(1.0), &mut slow_a);
        slow.render(&ctx_at(1.4), &mut slow_b);
        assert_eq!(slow_a, slow_b);

        let mut fast = sparkle();
        fast.speed = 20.0;
        let mut fast_a = Frame::black(200);
        let mut fast_b = Frame::black(200);
        fast.render(&ctx_at(1.0), &mut fast_a);
        fast.render(&ctx_at(1.4), &mut fast_b);
        assert_ne!(fast_a, fast_b);
    }

    #[test]
    fn hue_spread_produces_colors_the_base_color_does_not_contain() {
        let mut monochrome = sparkle();
        monochrome.color = Pixel::new(255, 0, 0, 0);
        let mut confetti = sparkle();
        confetti.color = Pixel::new(255, 0, 0, 0);
        confetti.hue_spread = 1.0;

        let mut mono_frame = Frame::black(200);
        let mut confetti_frame = Frame::black(200);
        monochrome.render(&ctx_at(1.0), &mut mono_frame);
        confetti.render(&ctx_at(1.0), &mut confetti_frame);

        assert!(mono_frame.iter().all(|p| p.g == 0 && p.b == 0), "a red sparkle should stay red");
        assert!(confetti_frame.iter().any(|p| p.g > 0 || p.b > 0), "spread should pull hues off pure red");
    }

    #[test]
    fn unlit_pixels_show_the_background() {
        let mut effect = sparkle();
        effect.density = 0.0;
        effect.background = Pixel::new(0, 0, 20, 0);
        let mut frame = Frame::black(200);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(0, 0, 20, 0)));
    }
}
