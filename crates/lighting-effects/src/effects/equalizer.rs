use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::noise::value_noise_1d;

/// How many points the peak-hold looks back over. Enough that the cap tracks a
/// recent maximum rather than the current value, cheap enough to do per column.
const PEAK_SAMPLES: usize = 24;

/// A spectrum analyser: one bouncing bar per fixture, each with a cap that
/// hangs at its recent peak and then sinks.
///
/// The cap is the whole trick. Without it the rig is just columns wobbling;
/// with it the eye reads a level being *measured*, which is what makes a meter
/// wall look like it is listening to the music.
///
/// It is not listening. There is no audio input here: the levels come from
/// layered noise, one lane per fixture, so the movement is convincing but it is
/// not synchronised to anything.
pub struct Equalizer {
    pub grid: Vec<GridCell>,
    /// Color at the bottom of each bar, and at the top of its travel.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// The cap that hangs above each bar. Set it equal to `color_b` to hide it.
    pub peak_color: Pixel,
    pub background: Pixel,
    /// How busy the bars are, in bounces per second.
    pub speed: f32,
    /// How long a cap hangs before it starts sinking, in seconds.
    pub hold_seconds: f32,
    /// How fast a cap sinks once it lets go, in rig-heights per second.
    pub peak_fall: f32,
    /// Raises the quiet moments so the wall never goes fully flat.
    pub floor: f32,
    pub intensity: f32,
}

impl Equalizer {
    /// The level of one column at one instant. Two octaves, so a bar has both
    /// a slow swell and a fast twitch the way a real band does.
    fn level(&self, seed: u64, column: u64, time: f32) -> f32 {
        let slow = value_noise_1d(seed, column * 2, time * self.speed);
        let fast = value_noise_1d(seed, column * 2 + 1, time * self.speed * 3.7);
        let mixed = slow * 0.65 + fast * 0.35;
        (self.floor + mixed * (1.0 - self.floor)).clamp(0.0, 1.0)
    }
}

impl Effect for Equalizer {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let Some(columns) = self.grid.iter().map(|cell| cell.columns).max() else { return };
        if columns == 0 {
            return;
        }

        let time = ctx.time_seconds as f32;
        let hold = self.hold_seconds.max(0.0);

        // Per column: the bar's level now, and where its cap has got to. A cap
        // is the highest level of the recent past, sunk by how long ago that
        // was — which needs no stored state to work out.
        let bars: Vec<(f32, f32)> = (0..columns as u64)
            .map(|column| {
                let level = self.level(ctx.seed, column, time);
                let mut peak = level;
                for step in 1..=PEAK_SAMPLES {
                    let age = hold * step as f32 / PEAK_SAMPLES as f32;
                    let past = self.level(ctx.seed, column, time - age);
                    peak = peak.max(past - age * self.peak_fall);
                }
                (level, peak.clamp(0.0, 1.0))
            })
            .collect();

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let rows = cell.rows.max(1);
            let (level, peak) = bars[cell.column];

            let bottom = cell.row as f32 / rows as f32;
            let top = (cell.row + 1) as f32 / rows as f32;

            let color = if bottom <= peak && peak < top {
                // The cap wins where it meets the bar: a level that has just
                // peaked should still show its marker.
                self.peak_color
            } else if top <= level {
                lerp_pixel(self.color_a, self.color_b, bottom)
            } else {
                self.background
            };

            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "equalizer",
            "color_a": self.color_a,
            "color_b": self.color_b,
            "peak_color": self.peak_color,
            "background": self.background,
            "speed": self.speed,
            "hold": self.hold_seconds,
            "peak_fall": self.peak_fall,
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
        RenderContext { total_pixels: 60, time_seconds, frame_index: 0, seed: 31, beat: 0.0 }
    }

    fn equalizer() -> Equalizer {
        Equalizer {
            grid: Rig::uniform(6, 10).logical_grid(),
            color_a: Pixel::new(0, 200, 80, 0),
            color_b: Pixel::new(255, 200, 0, 0),
            peak_color: Pixel::new(255, 255, 255, 60),
            background: Pixel::BLACK,
            speed: 1.5,
            hold_seconds: 1.2,
            peak_fall: 0.5,
            floor: 0.1,
            intensity: 1.0,
        }
    }

    fn lit(frame: &Frame, index: usize) -> bool {
        let p = frame.get(index).unwrap();
        p.r > 0 || p.g > 0 || p.b > 0
    }

    /// Height of the lit bar in one column, in pixels.
    fn bar_height(frame: &Frame, column: usize) -> usize {
        (0..10).filter(|row| lit(frame, column * 10 + row)).count()
    }

    #[test]
    fn the_columns_bounce_independently() {
        let mut effect = equalizer();
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(4.0), &mut frame);
        let heights: Vec<usize> = (0..6).map(|c| bar_height(&frame, c)).collect();
        assert!(heights.windows(2).any(|pair| pair[0] != pair[1]), "every bar was the same height: {heights:?}");
    }

    #[test]
    fn the_bars_move_over_time() {
        let mut effect = equalizer();
        let mut early = Frame::black(60);
        let mut late = Frame::black(60);
        effect.render(&ctx_at(1.0), &mut early);
        effect.render(&ctx_at(3.0), &mut late);
        assert_ne!(early, late);
    }

    #[test]
    fn a_cap_never_sits_below_its_own_bar() {
        // A cap hanging in the air above its bar is the point — that gap is
        // the recent peak the level has since fallen away from. What must
        // never happen is a cap *below* the bar it is tracking.
        let mut effect = equalizer();
        effect.hold_seconds = 3.0;
        effect.peak_fall = 0.0;
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(4.0), &mut frame);

        for column in 0..6 {
            let cap = (0..10).find(|row| *frame.get(column * 10 + row).unwrap() == effect.peak_color);
            let Some(cap) = cap else { continue };
            let bar_top = (0..10).filter(|row| lit(&frame, column * 10 + row) && *row != cap).max();
            if let Some(bar_top) = bar_top {
                assert!(cap >= bar_top, "column {column}: cap at {cap} sits under a bar reaching {bar_top}");
            }
        }
    }

    #[test]
    fn a_faster_fall_drags_the_caps_down() {
        let mut hanging = equalizer();
        hanging.peak_fall = 0.0;
        let mut sinking = equalizer();
        sinking.peak_fall = 4.0;

        let mut hanging_frame = Frame::black(60);
        let mut sinking_frame = Frame::black(60);
        hanging.render(&ctx_at(4.0), &mut hanging_frame);
        sinking.render(&ctx_at(4.0), &mut sinking_frame);

        let cap_height = |f: &Frame, effect: &Equalizer| {
            (0..60).filter(|i| *f.get(*i).unwrap() == effect.peak_color).map(|i| i % 10).sum::<usize>()
        };
        assert!(cap_height(&sinking_frame, &sinking) <= cap_height(&hanging_frame, &hanging));
    }

    #[test]
    fn the_floor_keeps_the_wall_from_going_flat() {
        let mut effect = equalizer();
        effect.floor = 0.6;
        let mut frame = Frame::black(60);
        effect.render(&ctx_at(4.0), &mut frame);
        for column in 0..6 {
            assert!(bar_height(&frame, column) >= 5, "column {column} dropped below the floor");
        }
    }

    #[test]
    fn a_stacked_pair_is_one_tall_bar() {
        let mut rig = Rig::uniform(2, 10);
        let base = rig.bars[0].clone();
        rig.set_bar_transform(1, base.x, 1.0, base.z, 0.0);

        let mut effect = equalizer();
        effect.grid = rig.logical_grid();
        effect.floor = 1.0;
        let mut frame = Frame::black(20);
        effect.render(&ctx_at(2.0), &mut frame);
        assert!(frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count() >= 19);
    }
}
