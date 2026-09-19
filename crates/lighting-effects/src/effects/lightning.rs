use lighting_core::Frame;
use serde_json::json;
use lighting_core::Pixel;

use crate::color::lerp_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

const SKY: Pixel = Pixel { r: 2, g: 3, b: 10, w: 0 };
const TICK_RATE: f64 = 8.0;
const LOOKBACK_TICKS: u64 = 6;

/// A dark storm sky with sudden per-bar strikes that flash bright and decay
/// fast — each bar flickers on its own schedule.
pub struct Lightning {
    pub pixels_per_bar: usize,
    pub color: Pixel,
    /// Probability a given bar strikes on any given tick, in [0.0, 1.0].
    pub strike_chance: f32,
    /// How quickly a strike fades, in decays per second.
    pub decay: f32,
}

impl Effect for Lightning {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }

        let current_tick = (ctx.time_seconds * TICK_RATE).floor() as u64;
        let bars = frame.len().div_ceil(self.pixels_per_bar) as u64;

        for bar_index in 0..bars {
            let mut brightness = 0.0f32;
            for back in 0..=LOOKBACK_TICKS.min(current_tick) {
                let tick = current_tick - back;
                if deterministic_unit(ctx.seed, bar_index, tick) < self.strike_chance {
                    let struck_at = tick as f64 / TICK_RATE;
                    let elapsed = (ctx.time_seconds - struck_at) as f32;
                    brightness = brightness.max((-elapsed * self.decay).exp());
                }
            }

            let color = lerp_pixel(SKY, self.color, brightness);
            let start = bar_index as usize * self.pixels_per_bar;
            let end = (start + self.pixels_per_bar).min(frame.len());
            for i in start..end {
                let _ = frame.set(i, color);
            }
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "lightning", "color": self.color, "strike_chance": self.strike_chance, "decay": self.decay })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_sky_when_nothing_has_struck() {
        let mut lightning = Lightning { pixels_per_bar: 10, color: Pixel::new(220, 220, 255, 255), strike_chance: 0.0, decay: 8.0 };
        let mut frame = Frame::black(20);
        let ctx = RenderContext { total_pixels: 20, time_seconds: 5.0, frame_index: 0, seed: 1 };
        lightning.render(&ctx, &mut frame);
        assert!(frame.iter().all(|p| *p == SKY));
    }

    #[test]
    fn always_striking_lights_every_bar() {
        let mut lightning = Lightning { pixels_per_bar: 10, color: Pixel::new(220, 220, 255, 255), strike_chance: 1.0, decay: 8.0 };
        let mut frame = Frame::black(20);
        let ctx = RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 1 };
        lightning.render(&ctx, &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(220, 220, 255, 255));
    }
}
