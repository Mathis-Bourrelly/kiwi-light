use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;
use crate::random::deterministic_unit;

/// How many arcs back to consider. Past this an arc of any usable life has
/// already died, so there is nothing to draw.
const LOOKBACK: u64 = 4;

/// Arcs that jump between fixtures, crawling across the rig along a jagged
/// path and crackling as they go.
///
/// `lightning` strikes a fixture: one column, on and decaying. An arc *travels*
/// — it leaves one fixture, reaches toward another, and while it is alive it
/// occupies a different height on every column it crosses. That jagged path is
/// what reads as electricity rather than as a flash.
pub struct Tesla {
    pub grid: Vec<GridCell>,
    /// The body of the arc, and its white-hot core.
    pub color: Pixel,
    pub core_color: Pixel,
    pub background: Pixel,
    /// New arcs per second.
    pub rate: f32,
    /// How long an arc lives, in seconds.
    pub life_seconds: f32,
    /// How far the arc's path strays up and down as it crosses the rig, in
    /// [0.0, 1.0] of a column. 0 gives a ruler-straight bolt.
    pub jitter: f32,
    /// Thickness of the arc, as a fraction of a column.
    pub thickness: f32,
    /// How hard the arc crackles: how much its brightness stutters along its
    /// length while it is alive.
    pub crackle: f32,
    pub intensity: f32,
}

impl Tesla {
    /// Brightness an arc contributes to one cell, or 0 if it does not reach it.
    fn arc_at(&self, ctx: &RenderContext, arc: u64, age: f32, column: usize, columns: usize, height: f32) -> f32 {
        let life = self.life_seconds.max(1e-3);
        if age < 0.0 || age > life {
            return 0.0;
        }

        let span = columns.max(1) as f32;
        let from = deterministic_unit(ctx.seed, arc, 1) * span;
        let to = deterministic_unit(ctx.seed, arc, 2) * span;
        let progress = (age / life).clamp(0.0, 1.0);

        // The arc reaches out over the first third of its life, then holds.
        let reach = (progress / 0.33).min(1.0);
        let tip = from + (to - from) * reach;
        let (near, far) = if from <= tip { (from, tip) } else { (tip, from) };
        let here = column as f32;
        if here < near - 0.5 || here > far + 0.5 {
            return 0.0;
        }

        // The path's height wanders along the rig, so the bolt is jagged
        // rather than level — sampled from noise keyed on the arc, so the same
        // arc always takes the same path.
        let path = 0.5 + (value_noise_1d(ctx.seed, arc.wrapping_mul(31), here * 0.9) - 0.5) * 2.0 * self.jitter;
        let distance = (height - path).abs();
        let thickness = self.thickness.max(1e-3);
        let across = (1.0 - distance / thickness).max(0.0);
        if across <= 0.0 {
            return 0.0;
        }

        // Fades over its life, and stutters along its length while alive.
        let fade = 1.0 - progress;
        let stutter = if self.crackle > 0.0 {
            let n = value_noise_1d(ctx.seed, arc.wrapping_mul(97), here * 2.5 + age * 30.0);
            1.0 - self.crackle.clamp(0.0, 1.0) * n
        } else {
            1.0
        };

        across * fade * stutter
    }
}

impl Effect for Tesla {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let Some(columns) = self.grid.iter().map(|cell| cell.columns).max() else { return };
        if columns == 0 {
            return;
        }

        let rate = self.rate.max(1e-3);
        let time = ctx.time_seconds as f32;
        let newest = (time * rate).floor().max(0.0) as u64;

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = cell.rows.max(1);
            let height = cell.row as f32 / (rows - 1).max(1) as f32;

            let mut brightness = 0.0f32;
            for back in 0..=LOOKBACK.min(newest) {
                let arc = newest - back;
                let age = time - arc as f32 / rate;
                brightness = brightness.max(self.arc_at(ctx, arc, age, cell.column, columns, height));
            }

            // The hottest part of an arc is white; the rest is its own color.
            let color = if brightness >= 0.85 {
                self.core_color
            } else {
                lerp_pixel(self.background, self.color, brightness)
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "tesla",
            "color": self.color,
            "core_color": self.core_color,
            "background": self.background,
            "rate": self.rate,
            "life": self.life_seconds,
            "jitter": self.jitter,
            "thickness": self.thickness,
            "crackle": self.crackle,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 80, time_seconds, frame_index: 0, seed: 51, beat: 0.0 }
    }

    fn tesla() -> Tesla {
        Tesla {
            grid: Rig::uniform(8, 10).logical_grid(),
            color: Pixel::new(120, 180, 255, 0),
            core_color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            rate: 2.0,
            life_seconds: 0.6,
            jitter: 0.35,
            thickness: 0.18,
            crackle: 0.0,
            intensity: 1.0,
        }
    }

    fn lit_columns(frame: &Frame) -> Vec<usize> {
        (0..8).filter(|c| (0..10).any(|r| frame.get(c * 10 + r).unwrap().b > 0)).collect()
    }

    #[test]
    fn an_arc_spans_several_fixtures_at_once() {
        // The point of the effect: an arc crosses the rig rather than lighting
        // one column the way `lightning` does.
        let mut effect = tesla();
        let mut widest = 0;
        for step in 0..40 {
            let mut frame = Frame::black(80);
            effect.render(&ctx_at(step as f64 * 0.1), &mut frame);
            widest = widest.max(lit_columns(&frame).len());
        }
        assert!(widest >= 2, "no arc ever reached past a single fixture");
    }

    #[test]
    fn the_arc_sits_at_different_heights_along_its_path() {
        // A level bolt is a wipe; the jagged path is what reads as electricity.
        let mut effect = tesla();
        effect.jitter = 0.45;
        effect.thickness = 0.1;

        let mut heights = Vec::new();
        for step in 0..40 {
            let mut frame = Frame::black(80);
            effect.render(&ctx_at(step as f64 * 0.1), &mut frame);
            let columns = lit_columns(&frame);
            if columns.len() < 2 {
                continue;
            }
            heights = columns
                .iter()
                .filter_map(|c| (0..10).find(|r| frame.get(c * 10 + r).unwrap().b > 0))
                .collect();
            if heights.len() >= 2 && heights.windows(2).any(|pair| pair[0] != pair[1]) {
                return;
            }
        }
        panic!("the arc stayed level across every fixture it crossed: {heights:?}");
    }

    #[test]
    fn no_jitter_gives_a_level_bolt() {
        let mut effect = tesla();
        effect.jitter = 0.0;
        effect.thickness = 0.1;
        for step in 0..40 {
            let mut frame = Frame::black(80);
            effect.render(&ctx_at(step as f64 * 0.1), &mut frame);
            let tops: Vec<usize> = lit_columns(&frame)
                .iter()
                .filter_map(|c| (0..10).find(|r| frame.get(c * 10 + r).unwrap().b > 0))
                .collect();
            assert!(tops.windows(2).all(|pair| pair[0] == pair[1]), "a level bolt wandered: {tops:?}");
        }
    }

    #[test]
    fn arcs_fade_out_rather_than_vanishing() {
        let mut effect = tesla();
        effect.rate = 1.0;
        let brightness = |effect: &mut Tesla, t: f64| {
            let mut frame = Frame::black(80);
            effect.render(&ctx_at(t), &mut frame);
            frame.iter().map(|p| p.b as u32).sum::<u32>()
        };
        // Within one arc's life, it should be dimmer later than earlier.
        let early = brightness(&mut effect, 2.05);
        let late = brightness(&mut effect, 2.5);
        assert!(late < early, "expected the arc to fade: {early} -> {late}");
    }

    #[test]
    fn a_zero_rate_does_not_divide_by_zero() {
        let mut effect = tesla();
        effect.rate = 0.0;
        let mut frame = Frame::black(80);
        effect.render(&ctx_at(3.0), &mut frame);
        assert_eq!(frame.len(), 80);
    }

    #[test]
    fn the_background_shows_where_no_arc_is() {
        let mut effect = tesla();
        effect.rate = 0.001;
        effect.background = Pixel::new(0, 0, 12, 0);
        let mut frame = Frame::black(80);
        effect.render(&ctx_at(0.5), &mut frame);
        assert!(frame.iter().filter(|p| **p == Pixel::new(0, 0, 12, 0)).count() > 40);
    }
}
