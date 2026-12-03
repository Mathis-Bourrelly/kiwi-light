use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// A build-up that fills, shakes, whites out and drops to nothing.
///
/// Every other effect here loops. This one has a shape: it starts, it tightens,
/// it breaks. That is what makes it a countdown rather than a background —
/// point `duration` at the clock on screen and the rig lands on the flash at
/// zero.
pub struct Charge {
    pub grid: Vec<GridCell>,
    /// Seconds from empty to the flash.
    pub duration_seconds: f64,
    /// Color at the start of the build, and at its peak. The fill sweeps
    /// between them around the color wheel as it climbs.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// The whiteout at the end, and how long it lasts.
    pub flash_color: Pixel,
    pub flash_seconds: f64,
    /// What is left once it has broken. Black is the hard cut to nothing.
    pub background: Pixel,
    /// How hard the fill line trembles as it rises. The shake grows with the
    /// build, so the rig is visibly straining by the end.
    pub shake: f32,
    /// How sharply the fill accelerates. 1 is a steady climb; higher holds it
    /// low and then rushes, which is what makes the end feel sudden.
    pub acceleration: f32,
    pub intensity: f32,
}

impl Effect for Charge {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let duration = self.duration_seconds.max(1e-3);
        let time = ctx.time_seconds;

        // Past the flash there is nothing left to show.
        if time >= duration + self.flash_seconds.max(0.0) {
            for i in 0..frame.len() {
                let _ = frame.set(i, scale_pixel(self.background, self.intensity));
            }
            return;
        }

        if time >= duration {
            let fade = if self.flash_seconds > 0.0 {
                1.0 - ((time - duration) / self.flash_seconds).clamp(0.0, 1.0) as f32
            } else {
                0.0
            };
            let color = lerp_pixel(self.background, self.flash_color, fade);
            for i in 0..frame.len() {
                let _ = frame.set(i, scale_pixel(color, self.intensity));
            }
            return;
        }

        let progress = (time / duration).clamp(0.0, 1.0) as f32;
        let level = progress.powf(self.acceleration.max(0.1));
        let tint = hue_sweep(self.color_a, self.color_b, progress);
        // The tremble is what sells the strain, so it grows with the build
        // rather than being a constant wobble.
        let shake = self.shake.max(0.0) * progress;

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = cell.rows.max(1);
            let height = cell.row as f32 / rows as f32;

            // Each column trembles on its own lane and faster as it climbs, so
            // the fill line frays instead of staying a ruled edge.
            let jitter = value_noise_1d(ctx.seed, cell.column as u64, time as f32 * (4.0 + 12.0 * progress)) - 0.5;
            let local_level = (level + jitter * shake).clamp(0.0, 1.0);

            let color = if height < local_level {
                // Brighter toward the fill line: the top of the column is the
                // part the eye follows upward.
                let closeness = if local_level > 0.0 { height / local_level } else { 0.0 };
                scale_pixel(tint, 0.45 + 0.55 * closeness)
            } else {
                self.background
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "charge",
            "duration": self.duration_seconds,
            "color_a": self.color_a,
            "color_b": self.color_b,
            "flash_color": self.flash_color,
            "flash": self.flash_seconds,
            "background": self.background,
            "shake": self.shake,
            "acceleration": self.acceleration,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 21, beat: 0.0 }
    }

    fn charge() -> Charge {
        Charge {
            grid: Rig::uniform(4, 10).logical_grid(),
            duration_seconds: 5.0,
            color_a: Pixel::new(120, 0, 0, 0),
            color_b: Pixel::new(255, 220, 60, 0),
            flash_color: Pixel::new(255, 255, 255, 255),
            flash_seconds: 0.35,
            background: Pixel::BLACK,
            shake: 0.0,
            acceleration: 1.8,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    #[test]
    fn it_fills_as_it_goes() {
        let mut effect = charge();
        let mut early = Frame::black(40);
        let mut late = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut early);
        effect.render(&ctx_at(4.0), &mut late);
        assert!(lit_count(&late) > lit_count(&early));
    }

    #[test]
    fn acceleration_holds_it_back_before_the_rush() {
        let mut steady = charge();
        steady.acceleration = 1.0;
        let mut rushing = charge();
        rushing.acceleration = 4.0;

        let mut steady_frame = Frame::black(40);
        let mut rushing_frame = Frame::black(40);
        steady.render(&ctx_at(2.0), &mut steady_frame);
        rushing.render(&ctx_at(2.0), &mut rushing_frame);

        assert!(lit_count(&rushing_frame) < lit_count(&steady_frame));
    }

    #[test]
    fn it_whites_out_at_the_end() {
        let mut effect = charge();
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(5.05), &mut frame);
        assert!(frame.iter().all(|p| p.r > 200 && p.g > 200 && p.b > 200), "the flash should cover the whole rig");
    }

    #[test]
    fn it_drops_to_the_background_once_the_flash_is_spent() {
        let mut effect = charge();
        effect.background = Pixel::new(0, 0, 10, 0);
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(9.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(0, 0, 10, 0)));
    }

    #[test]
    fn shake_frays_the_fill_line_between_columns() {
        let mut steady = charge();
        let mut shaking = charge();
        shaking.shake = 0.5;

        let mut steady_frame = Frame::black(40);
        let mut shaking_frame = Frame::black(40);
        steady.render(&ctx_at(3.0), &mut steady_frame);
        shaking.render(&ctx_at(3.0), &mut shaking_frame);

        assert_ne!(steady_frame, shaking_frame);
    }

    #[test]
    fn a_stacked_pair_fills_as_one_tall_column() {
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut effect = charge();
        effect.grid = rig.logical_grid();
        effect.acceleration = 1.0;
        let mut frame = Frame::black(20);
        // Halfway through: the lower bar full, the upper one dark.
        effect.render(&ctx_at(2.5), &mut frame);

        assert!(frame.get(4).unwrap().r > 0, "the lower bar should be inside the fill");
        assert_eq!(frame.get(15).unwrap().r, 0, "the upper bar should still be empty");
    }
}
