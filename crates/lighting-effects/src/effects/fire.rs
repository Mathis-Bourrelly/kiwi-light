use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{palette, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// Where each picked color sits on the heat ramp, coolest first.
const STOPS: [f32; 4] = [0.0, 0.38, 0.72, 1.0];

/// A rising flame per column: hottest at the base, cooling and flickering
/// toward the tip. The flame spans the whole column, so two bars stacked into
/// one 2m fixture burn as a single continuous fire rather than restarting
/// halfway up (docs section 58/59).
pub struct Fire {
    pub grid: Vec<GridCell>,
    /// The four colors of the heat ramp, coldest to hottest. Picking them
    /// outright is what makes green witch-fire or a cold blue flame a matter
    /// of choosing colors rather than of guessing at a hue offset.
    pub background: Pixel,
    pub ember: Pixel,
    pub flame: Pixel,
    pub tip: Pixel,
    /// How far up the column the flame reaches, in [0.0, 1.0].
    pub height: f32,
    /// Amount of flicker distortion, in [0.0, 1.0+].
    pub turbulence: f32,
    /// How fast the flicker evolves over time.
    pub speed: f32,
    /// How far the flame leans between columns — 0 makes every column flicker
    /// on its own, higher values make the flicker sweep sideways across the rig
    /// like a draught through the room.
    pub lean: f32,
    pub intensity: f32,
}

impl Effect for Fire {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let ramp = [
            (STOPS[0], self.background),
            (STOPS[1], self.ember),
            (STOPS[2], self.flame),
            (STOPS[3], self.tip),
        ];

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let local = if cell.rows <= 1 { 0.0 } else { cell.row as f32 / (cell.rows - 1) as f32 };

            let base_heat = if self.height > 0.0 { 1.0 - (local / self.height) } else { 0.0 };

            // One flicker lane per column, not per bar — otherwise the two
            // halves of a stacked fixture shimmer out of step. `lean` offsets
            // each column along the same lane so the flicker travels sideways
            // instead of every column dancing independently.
            let noise_x = local * 5.0 - ctx.time_seconds as f32 * self.speed + cell.column as f32 * self.lean;
            let flicker = value_noise_1d(ctx.seed, cell.column as u64, noise_x) - 0.5;

            let heat = base_heat + flicker * self.turbulence;
            let color = palette(&ramp, heat);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "fire",
            "background": self.background,
            "ember": self.ember,
            "flame": self.flame,
            "tip": self.tip,
            "height": self.height,
            "turbulence": self.turbulence,
            "speed": self.speed,
            "lean": self.lean,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 20, time_seconds, frame_index: 0, seed: 1, beat: 0.0 }
    }

    fn fire(grid: Vec<GridCell>) -> Fire {
        Fire {
            grid,
            background: Pixel::BLACK,
            ember: Pixel::new(90, 0, 0, 0),
            flame: Pixel::new(255, 120, 0, 0),
            tip: Pixel::new(255, 200, 60, 30),
            height: 1.0,
            turbulence: 0.0,
            speed: 1.0,
            lean: 0.0,
            intensity: 1.0,
        }
    }

    fn stacked() -> Vec<GridCell> {
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);
        rig.logical_grid()
    }

    #[test]
    fn a_stacked_column_burns_as_one_continuous_flame() {
        // The regression this whole grid abstraction exists for: heat must
        // fall monotonically from the base of the 2m fixture to its tip, not
        // reset to full halfway up where the second bar starts.
        let mut effect = fire(stacked());
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);

        let brightness: Vec<u16> = (0..20).map(|i| frame.get(i).unwrap().r as u16).collect();
        for pair in brightness.windows(2) {
            assert!(pair[1] <= pair[0], "heat must not climb back up the column: {brightness:?}");
        }
        assert!(brightness[0] > brightness[19], "the base should outshine the tip");
    }

    #[test]
    fn the_base_is_hotter_than_the_tip() {
        let mut effect = fire(Rig::uniform(2, 10).logical_grid());
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(0.0), &mut frame);
        assert!(frame.get(0).unwrap().r > frame.get(9).unwrap().r);
    }

    #[test]
    fn a_lower_height_shortens_the_flame() {
        let mut tall = fire(Rig::uniform(1, 10).logical_grid());
        let mut short = fire(Rig::uniform(1, 10).logical_grid());
        short.height = 0.3;

        let mut tall_frame = Frame::black(10);
        let mut short_frame = Frame::black(10);
        tall.render(&ctx_at(0.0), &mut tall_frame);
        short.render(&ctx_at(0.0), &mut short_frame);

        assert!(short_frame.get(5).unwrap().r < tall_frame.get(5).unwrap().r);
    }

    #[test]
    fn the_palette_colors_decide_what_the_flame_looks_like() {
        let mut orange = fire(Rig::uniform(1, 10).logical_grid());
        let mut green = fire(Rig::uniform(1, 10).logical_grid());
        green.ember = Pixel::new(0, 90, 0, 0);
        green.flame = Pixel::new(0, 255, 120, 0);
        green.tip = Pixel::new(60, 255, 200, 30);

        let mut orange_frame = Frame::black(10);
        let mut green_frame = Frame::black(10);
        orange.render(&ctx_at(0.0), &mut orange_frame);
        green.render(&ctx_at(0.0), &mut green_frame);

        assert!(orange_frame.get(0).unwrap().r > orange_frame.get(0).unwrap().g);
        assert!(green_frame.get(0).unwrap().g > green_frame.get(0).unwrap().r, "a green ramp should read green");
    }

    #[test]
    fn lean_makes_neighbouring_columns_flicker_out_of_step() {
        let mut upright = fire(Rig::uniform(4, 10).logical_grid());
        upright.turbulence = 1.0;
        let mut leaning = fire(Rig::uniform(4, 10).logical_grid());
        leaning.turbulence = 1.0;
        leaning.lean = 0.5;

        let mut upright_frame = Frame::black(40);
        let mut leaning_frame = Frame::black(40);
        upright.render(&ctx_at(1.0), &mut upright_frame);
        leaning.render(&ctx_at(1.0), &mut leaning_frame);

        assert_ne!(upright_frame, leaning_frame);
    }
}
