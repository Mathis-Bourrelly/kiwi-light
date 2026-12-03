use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::shape::Waveform;

/// Every column filled from its base up to a level, like a VU meter or a
/// health bar — the shape a tournament rig is asked for constantly (timers,
/// scores, countdowns) and that nothing here could previously draw.
///
/// The fill follows the column, so a fixture built from two stacked bars reads
/// as one tall meter rather than two half-full ones.
pub struct Meter {
    pub grid: Vec<GridCell>,
    /// Color of the filled part.
    pub color: Pixel,
    /// Color of the empty part above the level.
    pub background: Pixel,
    /// Color of the topmost lit pixel — the cap that makes a level readable at
    /// a glance. Set it equal to `color` for a plain fill.
    pub tip: Pixel,
    /// Fill height, in [0.0, 1.0] of the column.
    pub level: f32,
    /// How far the level swings around `level` — 0 holds it steady, which is
    /// what a static readout wants.
    pub bounce: f32,
    /// Rate of that swing, in cycles per second.
    pub speed: f32,
    pub waveform: Waveform,
    pub intensity: f32,
}

impl Effect for Meter {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let swing = self.waveform.sample(ctx.time_seconds as f32 * self.speed) - 0.5;
        let level = (self.level + swing * self.bounce * 2.0).clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = cell.rows.max(1);
            // A pixel is filled when the level covers its share of the column,
            // so level 1.0 lights the whole column and 0.0 lights none of it.
            let pixel_top = (cell.row + 1) as f32 / rows as f32;
            let pixel_bottom = cell.row as f32 / rows as f32;

            let color = if pixel_top <= level {
                // The cap sits on the highest fully-filled pixel.
                let next_top = (cell.row + 2) as f32 / rows as f32;
                if next_top > level {
                    self.tip
                } else {
                    self.color
                }
            } else if pixel_bottom < level {
                // The level falls inside this pixel: fade it by how much.
                let partial = (level - pixel_bottom) * rows as f32;
                lerp_pixel(self.background, self.tip, partial)
            } else {
                self.background
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "meter",
            "color": self.color,
            "background": self.background,
            "tip": self.tip,
            "level": self.level,
            "bounce": self.bounce,
            "speed": self.speed,
            "waveform": self.waveform,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 20, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn meter(grid: Vec<GridCell>, level: f32) -> Meter {
        Meter {
            grid,
            color: Pixel::new(0, 200, 60, 0),
            background: Pixel::BLACK,
            tip: Pixel::new(255, 255, 255, 0),
            level,
            bounce: 0.0,
            speed: 1.0,
            waveform: Waveform::Sine,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    #[test]
    fn a_full_level_lights_every_pixel() {
        let mut effect = meter(Rig::uniform(2, 10).logical_grid(), 1.0);
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(lit_count(&frame), 20);
    }

    #[test]
    fn an_empty_level_lights_nothing() {
        let mut effect = meter(Rig::uniform(2, 10).logical_grid(), 0.0);
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(lit_count(&frame), 0);
    }

    #[test]
    fn half_full_lights_half_of_each_column() {
        let mut effect = meter(Rig::uniform(2, 10).logical_grid(), 0.5);
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(lit_count(&frame), 10, "5 of 10 rows in each of 2 columns");
    }

    #[test]
    fn a_stacked_pair_fills_as_one_tall_meter() {
        // Half of a 2m fixture means the lower bar full and the upper dark —
        // not each bar half full.
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut effect = meter(rig.logical_grid(), 0.5);
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);

        // Logical order runs up the column, so the lower half is indices 0..10.
        for i in 0..10 {
            assert!(frame.get(i).unwrap().g > 0, "pixel {i} should be inside the fill");
        }
        for i in 10..20 {
            assert_eq!(frame.get(i).unwrap().g, 0, "pixel {i} should be above the fill");
        }
    }

    #[test]
    fn the_tip_caps_the_fill_in_its_own_color() {
        let mut effect = meter(Rig::uniform(1, 10).logical_grid(), 0.5);
        let mut frame = Frame::black(10);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(4).unwrap(), Pixel::new(255, 255, 255, 0), "top lit pixel is the tip");
        assert_eq!(*frame.get(3).unwrap(), Pixel::new(0, 200, 60, 0), "below it is the fill color");
    }

    #[test]
    fn bounce_makes_the_level_move() {
        let grid = Rig::uniform(2, 10).logical_grid();
        let mut effect = meter(grid, 0.5);
        effect.bounce = 0.4;

        let mut low = Frame::black(20);
        let mut high = Frame::black(20);
        effect.render(&ctx_at(0.75), &mut low);
        effect.render(&ctx_at(0.25), &mut high);
        assert!(lit_count(&high) > lit_count(&low));
    }
}
