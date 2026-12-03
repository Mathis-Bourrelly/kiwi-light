use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// How many samples a streak is built from. Six is enough that a tail reads as
/// continuous at 60 px/bar without costing a visible amount of frame time.
const TAIL_STEPS: usize = 6;

/// Sparse particles travelling along each column: embers rising, rain falling,
/// snow settling — whatever the color and direction say.
///
/// This replaces the separate `rain` and `embers` effects, which were the same
/// thresholded-noise algorithm differing only in a hardcoded color and the sign
/// of the time term. Both names still load and build this with their original
/// look, so existing shows are unaffected.
///
/// Travel follows the column, not the physical bar, so two bars stacked into
/// one 2m fixture carry a particle across the seam instead of restarting it.
pub struct Particles {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// Roughly the fraction of pixels lit at any instant, in [0.0, 1.0].
    pub density: f32,
    /// Travel rate. Positive falls toward the column's base, negative rises.
    pub speed: f32,
    /// How finely grained the particles are — higher packs in more, smaller ones.
    pub scale: f32,
    /// Length of the streak each particle drags behind it, as a fraction of
    /// the column. 0 gives the bare dots the old `rain`/`embers` produced.
    pub tail: f32,
    pub intensity: f32,
}

impl Particles {
    /// Brightness of a single noise sample once the density threshold is applied.
    fn sample(&self, ctx: &RenderContext, column: u64, local: f32, threshold: f32) -> f32 {
        let noise_x = local * self.scale + ctx.time_seconds as f32 * self.speed;
        let n = value_noise_1d(ctx.seed, column, noise_x);
        if n > threshold {
            (n - threshold) / (1.0 - threshold).max(1e-4)
        } else {
            0.0
        }
    }
}

impl Effect for Particles {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let threshold = 1.0 - self.density.clamp(0.0, 1.0);
        let tail = self.tail.max(0.0);

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let local = if cell.rows <= 1 { 0.0 } else { cell.row as f32 / (cell.rows - 1) as f32 };
            let column = cell.column as u64;

            let brightness = if tail <= 0.0 {
                self.sample(ctx, column, local, threshold)
            } else {
                // Look back along the direction of travel: whatever passed
                // through here recently is still glowing, fading with age.
                // Sampling *ahead* in travel terms means looking where the
                // particle came from, hence the sign of `speed`.
                let mut brightest = 0.0f32;
                for step in 0..=TAIL_STEPS {
                    let age = step as f32 / TAIL_STEPS as f32;
                    let behind = local - age * tail * self.speed.signum();
                    let faded = self.sample(ctx, column, behind, threshold) * (-age * 3.0).exp();
                    brightest = brightest.max(faded);
                }
                brightest
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "particles",
            "color": self.color,
            "background": self.background,
            "density": self.density,
            "speed": self.speed,
            "scale": self.scale,
            "tail": self.tail,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 7, beat: 0.0 }
    }

    fn particles(grid: Vec<GridCell>) -> Particles {
        Particles {
            grid,
            color: Pixel::new(60, 130, 220, 40),
            background: Pixel::BLACK,
            density: 0.15,
            speed: 3.0,
            scale: 10.0,
            tail: 0.0,
            intensity: 1.0,
        }
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    #[test]
    fn density_controls_how_much_of_the_rig_lights_up() {
        let grid = Rig::uniform(4, 10).logical_grid();
        let mut sparse = particles(grid.clone());
        sparse.density = 0.05;
        let mut dense = particles(grid);
        dense.density = 0.8;

        let mut sparse_frame = Frame::black(40);
        let mut dense_frame = Frame::black(40);
        sparse.render(&ctx_at(1.0), &mut sparse_frame);
        dense.render(&ctx_at(1.0), &mut dense_frame);

        assert!(lit_count(&dense_frame) > lit_count(&sparse_frame));
    }

    #[test]
    fn a_tail_lights_more_pixels_than_bare_dots() {
        let grid = Rig::uniform(4, 10).logical_grid();
        let mut dots = particles(grid.clone());
        let mut streaks = particles(grid);
        streaks.tail = 0.4;

        let mut dot_frame = Frame::black(40);
        let mut streak_frame = Frame::black(40);
        dots.render(&ctx_at(1.0), &mut dot_frame);
        streaks.render(&ctx_at(1.0), &mut streak_frame);

        assert!(
            lit_count(&streak_frame) > lit_count(&dot_frame),
            "streaks {} should cover more than dots {}",
            lit_count(&streak_frame),
            lit_count(&dot_frame)
        );
    }

    #[test]
    fn reversing_speed_reverses_travel() {
        // Falling and rising must not render identically, or the merged effect
        // could not stand in for both `rain` and `embers`.
        let grid = Rig::uniform(4, 10).logical_grid();
        let mut falling = particles(grid.clone());
        let mut rising = particles(grid);
        rising.speed = -3.0;

        let mut falling_frame = Frame::black(40);
        let mut rising_frame = Frame::black(40);
        falling.render(&ctx_at(1.0), &mut falling_frame);
        rising.render(&ctx_at(1.0), &mut rising_frame);

        assert_ne!(falling_frame, rising_frame);
    }

    #[test]
    fn a_stacked_column_is_one_continuous_run() {
        // Two stacked bars share a column, so a particle crossing the seam
        // sees 20 continuous rows rather than two independent 10-row runs.
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut stacked_frame = Frame::black(20);
        particles(rig.logical_grid()).render(&ctx_at(1.0), &mut stacked_frame);
        let mut apart_frame = Frame::black(20);
        particles(Rig::uniform(2, 10).logical_grid()).render(&ctx_at(1.0), &mut apart_frame);

        assert_ne!(stacked_frame, apart_frame);
    }

    #[test]
    fn the_background_shows_where_no_particle_is() {
        let mut effect = particles(Rig::uniform(4, 10).logical_grid());
        effect.density = 0.0;
        effect.background = Pixel::new(0, 0, 30, 0);
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(0, 0, 30, 0)));
    }
}
