use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Soft drifting curtains of color up each column — the northern-lights look.
///
/// The curtain follows the column rather than the bar, so a fixture built from
/// two stacked bars carries one continuous curtain across the seam.
pub struct Aurora {
    pub grid: Vec<GridCell>,
    pub speed: f32,
    pub scale: f32,
    /// The two colors the curtain sweeps between. It travels round the color
    /// wheel from one to the other, so green to violet passes through cyan and
    /// blue the way a real aurora does.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Brightness of the darkest part of the curtain, in [0.0, 1.0]. Raising it
    /// keeps the rig from ever dropping to black between curtains.
    pub floor: f32,
    pub intensity: f32,
}

impl Effect for Aurora {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let floor = self.floor.clamp(0.0, 1.0);

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let local = if cell.rows <= 1 { 0.0 } else { cell.row as f32 / (cell.rows - 1) as f32 };

            let n = value_noise_1d(
                ctx.seed,
                cell.column as u64,
                local * self.scale + ctx.time_seconds as f32 * self.speed,
            );
            let tint = hue_sweep(self.color_a, self.color_b, n);
            let brightness = (floor + n * (1.0 - floor)) * self.intensity;
            let _ = frame.set(i, scale_pixel(tint, brightness));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "aurora",
            "speed": self.speed,
            "scale": self.scale,
            "color_a": self.color_a,
            "color_b": self.color_b,
            "floor": self.floor,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 9, beat: 0.0 }
    }

    fn aurora(grid: Vec<GridCell>) -> Aurora {
        Aurora {
            grid,
            speed: 0.15,
            scale: 2.0,
            color_a: Pixel::new(20, 230, 120, 0),
            color_b: Pixel::new(150, 60, 230, 0),
            floor: 0.25,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_curtain_stays_between_its_two_colors() {
        let mut effect = aurora(Rig::uniform(4, 10).logical_grid());
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);
        // Greens through violet: red never leads.
        assert!(frame.iter().all(|p| p.r <= p.g.max(p.b)), "aurora drifted into the reds");
    }

    #[test]
    fn the_floor_keeps_the_rig_off_black() {
        let mut effect = aurora(Rig::uniform(4, 10).logical_grid());
        effect.floor = 0.5;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(1.0), &mut frame);
        assert!(frame.iter().all(|p| p.r > 0 || p.g > 0 || p.b > 0));
    }

    #[test]
    fn a_stacked_column_drifts_as_one_curtain() {
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut stacked = Frame::black(20);
        aurora(rig.logical_grid()).render(&ctx_at(1.0), &mut stacked);
        let mut apart = Frame::black(20);
        aurora(Rig::uniform(2, 10).logical_grid()).render(&ctx_at(1.0), &mut apart);

        assert_ne!(stacked, apart);
    }
}
