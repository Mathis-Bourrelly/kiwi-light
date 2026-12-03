use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

const TICK_RATE: f64 = 8.0;
const LOOKBACK_TICKS: u64 = 6;

/// A dark storm sky with sudden strikes that flash bright and decay fast.
///
/// Each column flickers on its own schedule, so a fixture built from two
/// stacked bars lights along its whole height at once instead of its halves
/// firing independently.
pub struct Lightning {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    /// The sky between strikes. Was a fixed near-black; a lit sky turns this
    /// into a thunderstorm rather than strikes in a void.
    pub background: Pixel,
    /// Probability a given column strikes on any given tick, in [0.0, 1.0].
    pub strike_chance: f32,
    /// How quickly a strike fades, in decays per second.
    pub decay: f32,
    /// How much of a strike spills onto the neighbouring columns, in [0.0, 1.0].
    /// 0 keeps strikes to a single fixture; higher values light the room.
    pub spill: f32,
    pub intensity: f32,
}

impl Effect for Lightning {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let Some(columns) = self.grid.iter().map(|cell| cell.columns).max() else { return };
        if columns == 0 {
            return;
        }

        let current_tick = (ctx.time_seconds * TICK_RATE).floor() as u64;

        // Roll each column's strike once, then paint every pixel that belongs
        // to it — a column's pixels are not necessarily one contiguous run.
        let struck: Vec<f32> = (0..columns as u64)
            .map(|column| {
                let mut brightness = 0.0f32;
                for back in 0..=LOOKBACK_TICKS.min(current_tick) {
                    let tick = current_tick - back;
                    if deterministic_unit(ctx.seed, column, tick) < self.strike_chance {
                        let struck_at = tick as f64 / TICK_RATE;
                        let elapsed = (ctx.time_seconds - struck_at) as f32;
                        brightness = brightness.max((-elapsed * self.decay).exp());
                    }
                }
                brightness
            })
            .collect();

        // Spill is applied as a second pass so a column cannot feed back into
        // the neighbour that just lit it.
        let spill = self.spill.clamp(0.0, 1.0);
        let lit: Vec<f32> = (0..columns)
            .map(|column| {
                let mut value = struck[column];
                if spill > 0.0 {
                    if column > 0 {
                        value = value.max(struck[column - 1] * spill);
                    }
                    if column + 1 < columns {
                        value = value.max(struck[column + 1] * spill);
                    }
                }
                value
            })
            .collect();

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };
            let color = lerp_pixel(self.background, self.color, lit[cell.column]);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "lightning",
            "color": self.color,
            "background": self.background,
            "strike_chance": self.strike_chance,
            "decay": self.decay,
            "spill": self.spill,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 40, time_seconds, frame_index: 0, seed: 2, beat: 0.0 }
    }

    fn lightning(grid: Vec<GridCell>) -> Lightning {
        Lightning {
            grid,
            color: Pixel::new(220, 220, 255, 255),
            background: Pixel::new(2, 3, 10, 0),
            strike_chance: 0.08,
            decay: 8.0,
            spill: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn a_zero_chance_leaves_the_sky_untouched() {
        let mut effect = lightning(Rig::uniform(4, 10).logical_grid());
        effect.strike_chance = 0.0;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(5.0), &mut frame);
        assert!(frame.iter().all(|p| *p == Pixel::new(2, 3, 10, 0)));
    }

    #[test]
    fn a_certain_chance_lights_every_column() {
        let mut effect = lightning(Rig::uniform(4, 10).logical_grid());
        effect.strike_chance = 1.0;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(5.0), &mut frame);
        assert!(frame.iter().all(|p| p.b > 200));
    }

    #[test]
    fn a_strike_lights_a_whole_column_at_once() {
        let mut effect = lightning(Rig::uniform(4, 10).logical_grid());
        effect.strike_chance = 1.0;
        let mut frame = Frame::black(40);
        effect.render(&ctx_at(5.0), &mut frame);
        // Every pixel of bar 0 shares one brightness, since they share a column.
        let first = frame.get(0).unwrap().b;
        for p in 1..10 {
            assert_eq!(frame.get(p).unwrap().b, first);
        }
    }

    #[test]
    fn spill_lights_the_neighbours_of_a_struck_column() {
        let grid = Rig::uniform(4, 10).logical_grid();
        let mut contained = lightning(grid.clone());
        contained.strike_chance = 0.3;
        let mut spilling = lightning(grid);
        spilling.strike_chance = 0.3;
        spilling.spill = 0.8;

        let mut contained_frame = Frame::black(40);
        let mut spilling_frame = Frame::black(40);
        contained.render(&ctx_at(3.0), &mut contained_frame);
        spilling.render(&ctx_at(3.0), &mut spilling_frame);

        let brightness = |f: &Frame| f.iter().map(|p| p.b as u32).sum::<u32>();
        assert!(brightness(&spilling_frame) >= brightness(&contained_frame));
    }
}
