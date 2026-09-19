use lighting_core::Frame;
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;
use lighting_core::Pixel;

/// A ring that expands from the center of the whole rig — across bars
/// (left-right) as well as up each bar's height — out to every corner, then
/// loops. Unlike `center_out`, which only travels along a single bar's
/// length, this treats the rig as a 2D grid (docs section 59-60: layout).
pub struct Circle {
    pub pixels_per_bar: usize,
    pub color: Pixel,
    pub speed: f32,
    pub width: f32,
    pub intensity: f32,
}

impl Effect for Circle {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        if self.pixels_per_bar == 0 {
            return;
        }
        let total_bars = (ctx.total_pixels / self.pixels_per_bar).max(1);

        let half_bars = (total_bars as f32 - 1.0) / 2.0;
        let half_height = (self.pixels_per_bar as f32 - 1.0) / 2.0;
        let radius = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0 + self.width);

        for i in 0..frame.len() {
            let bar_index = (i / self.pixels_per_bar) as f32;
            let local_index = (i % self.pixels_per_bar) as f32;

            let x = if half_bars > 0.0 { (bar_index - half_bars) / half_bars } else { 0.0 };
            let y = if half_height > 0.0 { (local_index - half_height) / half_height } else { 0.0 };
            let distance = (x * x + y * y).sqrt() / std::f32::consts::SQRT_2;

            let brightness = (1.0 - (distance - radius).abs() / self.width).max(0.0);
            let _ = frame.set(i, scale_pixel(self.color, brightness * self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({ "type": "circle", "color": self.color, "speed": self.speed, "width": self.width, "intensity": self.intensity })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 100, time_seconds, frame_index: 0, seed: 0 }
    }

    #[test]
    fn near_center_is_brighter_than_the_far_corner_at_time_zero() {
        let mut circle = Circle { pixels_per_bar: 10, color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.15, intensity: 1.0 };
        let mut frame = Frame::black(100);
        circle.render(&ctx_at(0.0), &mut frame);
        // 10 bars of 10 pixels: nearest grid point to the true center (4.5, 4.5).
        let near_center_index = 4 * 10 + 4;
        assert!(frame.get(near_center_index).unwrap().r > frame.get(0).unwrap().r);
    }

    #[test]
    fn far_corner_is_dark_at_time_zero() {
        let mut circle = Circle { pixels_per_bar: 10, color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.1, intensity: 1.0 };
        let mut frame = Frame::black(100);
        circle.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
        assert_eq!(*frame.get(99).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn ring_reaches_the_corners_partway_through_the_loop() {
        let mut circle = Circle { pixels_per_bar: 10, color: Pixel::new(255, 255, 255, 255), speed: 1.0, width: 0.2, intensity: 1.0 };
        let mut frame = Frame::black(100);
        circle.render(&ctx_at(1.0), &mut frame);
        assert!(frame.get(0).unwrap().r > 0);
    }
}
