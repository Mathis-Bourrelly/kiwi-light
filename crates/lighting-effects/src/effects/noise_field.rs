use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::field;
use crate::noise::fbm_2d;

/// A drifting field of noise, as a raw material.
///
/// Fire, plasma, aurora and water each grow a noise field inside themselves
/// and then spend it on one look. This is the field on its own, with nothing
/// spent: two colors, how big the features are, how fast they drift.
///
/// It earns its place as a *mask*. Multiplied under anything else, it is the
/// difference between a flat wash and a surface with weather on it — and the
/// thing being weathered does not have to know noise exists.
pub struct NoiseField {
    pub grid: Vec<GridCell>,
    pub low: Pixel,
    pub high: Pixel,
    /// How many features fit across the rig. Low is cloudy, high is grainy.
    pub scale: f32,
    /// How fast the field drifts, in fields per second.
    pub speed: f32,
    /// How far it slides sideways as it drifts, so the texture travels rather
    /// than only boiling in place.
    pub drift: f32,
    /// Layers of detail, 1 to 6.
    pub octaves: u32,
    /// Pushes values toward the two ends: 0 leaves the field soft, 1 makes it
    /// nearly two-tone, which is what turns it into a hard mask.
    pub contrast: f32,
    pub intensity: f32,
}

impl NoiseField {
    /// The field's value at a point, in [0.0, 1.0].
    fn value(&self, x: f32, y: f32, seed: u64, time: f32) -> f32 {
        let scale = self.scale.max(0.01);
        let raw = fbm_2d(
            seed,
            0,
            x * scale + time * self.drift,
            y * scale + time * self.speed,
            self.octaves,
        );

        // A smoothstep run repeatedly: each pass pulls the middle further
        // toward whichever end it is nearer, without ever leaving [0, 1].
        let contrast = self.contrast.clamp(0.0, 1.0);
        let passes = (contrast * 4.0).round() as u32;
        let mut value = raw;
        for _ in 0..passes {
            value = value * value * (3.0 - 2.0 * value);
        }
        value
    }
}

impl Effect for NoiseField {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let time = ctx.time_seconds as f32;

        for i in 0..frame.len() {
            let (x, y) = field::point(&self.grid, ctx, i);
            let value = self.value(x, y, ctx.seed, time);
            let _ = frame.set(i, scale_pixel(lerp_pixel(self.low, self.high, value), self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "noise",
            "low": self.low,
            "high": self.high,
            "scale": self.scale,
            "speed": self.speed,
            "drift": self.drift,
            "octaves": self.octaves,
            "contrast": self.contrast,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    fn ctx_at(total_pixels: usize, time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels, time_seconds, frame_index: 0, seed: 77, beat: 0.0 }
    }

    fn field_effect() -> NoiseField {
        NoiseField {
            grid: grid(10, 10),
            low: Pixel::BLACK,
            high: Pixel::new(255, 255, 255, 0),
            scale: 3.0,
            speed: 0.3,
            drift: 0.0,
            octaves: 3,
            contrast: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_field_varies_in_both_directions() {
        // A field that only varies along the rig is stripes, which is exactly
        // what this effect exists to stop being.
        let mut effect = field_effect();
        let mut frame = Frame::black(100);
        effect.render(&ctx_at(100, 0.0), &mut frame);

        let up_a_bar = (0..10).map(|row| frame.get(row).unwrap().r).collect::<Vec<_>>();
        assert!(up_a_bar.iter().any(|v| *v != up_a_bar[0]), "one bar is a flat color: {up_a_bar:?}");

        let across = (0..10).map(|column| frame.get(column * 10).unwrap().r).collect::<Vec<_>>();
        assert!(across.iter().any(|v| *v != across[0]), "every bar is identical: {across:?}");
    }

    #[test]
    fn it_drifts_over_time() {
        let mut effect = field_effect();
        let mut early = Frame::black(100);
        let mut later = Frame::black(100);
        effect.render(&ctx_at(100, 0.0), &mut early);
        effect.render(&ctx_at(100, 2.0), &mut later);
        assert_ne!(early, later);
    }

    #[test]
    fn a_speed_of_zero_holds_it_still() {
        let mut effect = field_effect();
        effect.speed = 0.0;
        let mut early = Frame::black(100);
        let mut later = Frame::black(100);
        effect.render(&ctx_at(100, 0.0), &mut early);
        effect.render(&ctx_at(100, 9.0), &mut later);
        assert_eq!(early, later);
    }

    #[test]
    fn contrast_pushes_the_field_toward_its_two_ends() {
        let mut soft = field_effect();
        let mut hard = field_effect();
        hard.contrast = 1.0;

        let mut soft_frame = Frame::black(100);
        let mut hard_frame = Frame::black(100);
        soft.render(&ctx_at(100, 0.0), &mut soft_frame);
        hard.render(&ctx_at(100, 0.0), &mut hard_frame);

        // Distance from mid grey, summed: a harder field sits further out.
        let spread = |frame: &Frame| -> i32 {
            (0..100).map(|i| (frame.get(i).unwrap().r as i32 - 128).abs()).sum()
        };
        assert!(spread(&hard_frame) > spread(&soft_frame), "contrast did not harden the field");
    }

    #[test]
    fn the_same_seed_gives_the_same_field() {
        let mut once = field_effect();
        let mut twice = field_effect();
        let mut a = Frame::black(100);
        let mut b = Frame::black(100);
        once.render(&ctx_at(100, 1.5), &mut a);
        twice.render(&ctx_at(100, 1.5), &mut b);
        assert_eq!(a, b);
    }
}
