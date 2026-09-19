use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::lerp_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Classic fire palette: black at the base, through dark red, red-orange,
/// orange, up to a pale yellow flame tip.
const PALETTE: [(f32, Pixel); 5] = [
    (0.0, Pixel { r: 0, g: 0, b: 0, w: 0 }),
    (0.35, Pixel { r: 90, g: 0, b: 0, w: 0 }),
    (0.6, Pixel { r: 230, g: 40, b: 0, w: 0 }),
    (0.82, Pixel { r: 255, g: 120, b: 0, w: 0 }),
    (1.0, Pixel { r: 255, g: 200, b: 60, w: 30 }),
];

fn fire_palette(heat: f32) -> Pixel {
    let heat = heat.clamp(0.0, 1.0);
    for window in PALETTE.windows(2) {
        let (pos_a, color_a) = window[0];
        let (pos_b, color_b) = window[1];
        if heat <= pos_b {
            let span = pos_b - pos_a;
            let t = if span > 0.0 { (heat - pos_a) / span } else { 0.0 };
            return lerp_pixel(color_a, color_b, t);
        }
    }
    PALETTE[PALETTE.len() - 1].1
}

/// A per-bar rising flame: hottest at the base (pixel 0 of each bar), cooling
/// and flickering towards the tip. Assumes every bar has `pixels_per_bar`
/// pixels and that pixel 0 is the physical base (docs section 58/59).
pub struct Fire {
    pub pixels_per_bar: usize,
    /// How far up the bar the flame reaches, in [0.0, 1.0].
    pub height: f32,
    /// Amount of flicker distortion, in [0.0, 1.0+].
    pub turbulence: f32,
    /// How fast the flicker evolves over time.
    pub speed: f32,
}

impl Effect for Fire {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }

        for i in 0..frame.len() {
            let bar_index = (i / self.pixels_per_bar) as u64;
            let local_index = i % self.pixels_per_bar;
            let local = if self.pixels_per_bar <= 1 {
                0.0
            } else {
                local_index as f32 / (self.pixels_per_bar - 1) as f32
            };

            let base_heat = if self.height > 0.0 { 1.0 - (local / self.height) } else { 0.0 };

            let noise_x = local * 5.0 - ctx.time_seconds as f32 * self.speed;
            let flicker = value_noise_1d(ctx.seed, bar_index, noise_x) - 0.5;

            let heat = base_heat + flicker * self.turbulence;
            let _ = frame.set(i, fire_palette(heat));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "fire",
            "height": self.height,
            "turbulence": self.turbulence,
            "speed": self.speed,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 20, time_seconds, frame_index: 0, seed: 42 }
    }

    #[test]
    fn base_of_bar_is_hottest() {
        let mut fire = Fire { pixels_per_bar: 10, height: 1.0, turbulence: 0.0, speed: 1.0 };
        let mut frame = Frame::black(20);
        fire.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), fire_palette(1.0));
    }

    #[test]
    fn tip_is_dark_when_height_is_short() {
        let mut fire = Fire { pixels_per_bar: 10, height: 0.2, turbulence: 0.0, speed: 1.0 };
        let mut frame = Frame::black(20);
        fire.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(9).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn same_time_and_seed_are_reproducible() {
        let mut fire = Fire { pixels_per_bar: 10, height: 0.7, turbulence: 0.4, speed: 2.0 };
        let ctx = ctx_at(1.5);

        let mut frame_a = Frame::black(20);
        fire.render(&ctx, &mut frame_a);
        let mut frame_b = Frame::black(20);
        fire.render(&ctx, &mut frame_b);

        assert_eq!(frame_a, frame_b);
    }

    #[test]
    fn each_bar_flickers_independently() {
        let mut fire = Fire { pixels_per_bar: 10, height: 0.9, turbulence: 0.8, speed: 1.0 };
        let mut frame = Frame::black(20);
        fire.render(&ctx_at(3.7), &mut frame);
        assert_ne!(*frame.get(5).unwrap(), *frame.get(15).unwrap());
    }
}
