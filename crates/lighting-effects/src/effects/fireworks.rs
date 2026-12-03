use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{hue_sweep, palette, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::random::deterministic_unit;

/// How a spark cools as it dies: white-hot, through its own color, to nothing.
const COOLING: [f32; 3] = [1.0, 0.45, 0.0];

/// Shells that climb, burst, and rain sparks that fall under gravity.
///
/// This is the one effect here with actual physics. A spark has a velocity and
/// is pulled down, so its arc slows at the top and speeds up on the way back —
/// the timing no amount of noise imitates, and the reason a burst reads as
/// *falling* rather than as fading.
///
/// It keeps no state. A shell's launch time, fixture, color and every spark's
/// direction come from hashing its number, and its position is worked out from
/// its age — so the effect can be rebuilt mid-show (a bar moved, a cue edited)
/// and carry on exactly where it was.
pub struct Fireworks {
    pub grid: Vec<GridCell>,
    /// Shells launched per second.
    pub rate: f32,
    /// Sparks per burst.
    pub sparks: usize,
    /// Seconds a shell takes to climb before it bursts.
    pub rise_seconds: f32,
    /// How high it bursts, in [0.0, 1.0] of a column.
    pub burst_height: f32,
    /// How far sparks fly, in fixtures across and column-heights up.
    pub spread: f32,
    /// How hard sparks are pulled back down.
    pub gravity: f32,
    /// Seconds a spark burns for.
    pub life_seconds: f32,
    /// How large a spark's glow is, in grid cells.
    pub size: f32,
    /// Shell colors are drawn between these two, around the color wheel.
    pub color_a: Pixel,
    pub color_b: Pixel,
    /// Color of the climbing shell before it bursts.
    pub trail_color: Pixel,
    pub background: Pixel,
    pub intensity: f32,
}

impl Fireworks {
    /// Where a shell bursts, and in what color.
    fn shell(&self, seed: u64, shell: u64, columns: usize) -> (f32, f32, Pixel) {
        let column = deterministic_unit(seed, shell, 1) * columns.max(1) as f32;
        let height = self.burst_height * (0.75 + 0.25 * deterministic_unit(seed, shell, 2));
        let color = hue_sweep(self.color_a, self.color_b, deterministic_unit(seed, shell, 3));
        (column, height, color)
    }
}

impl Effect for Fireworks {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let Some(columns) = self.grid.iter().map(|cell| cell.columns).max() else { return };
        if columns == 0 {
            return;
        }

        let rate = self.rate.max(1e-3);
        let time = ctx.time_seconds as f32;
        let rise = self.rise_seconds.max(1e-3);
        let life = self.life_seconds.max(1e-3);
        let size = self.size.max(1e-3);
        let sparks = self.sparks.max(1);

        // Every shell still in the air or still burning.
        let oldest = ((rise + life) * rate).ceil() as u64 + 1;
        let newest = (time * rate).floor().max(0.0) as u64;

        // Accumulate light per cell: sparks overlap, and overlapping light adds.
        let mut lit: Vec<(f32, Pixel)> = vec![(0.0, Pixel::BLACK); frame.len()];

        for back in 0..=oldest.min(newest) {
            let shell = newest - back;
            let age = time - shell as f32 / rate;
            if age < 0.0 || age > rise + life {
                continue;
            }

            let (column, burst_height, color) = self.shell(ctx.seed, shell, columns);

            if age < rise {
                // Climbing: decelerating, so it hangs at the top before it goes.
                let u = age / rise;
                let height = burst_height * (2.0 * u - u * u);
                for i in 0..frame.len() {
                    let Some(cell) = self.grid.get(i) else { continue };
                    let rows = cell.rows.max(1);
                    let cell_height = cell.row as f32 / (rows - 1).max(1) as f32;
                    let dx = cell.column as f32 - column;
                    let dy = (cell_height - height) * rows as f32 / 4.0;
                    let glow = (-(dx * dx + dy * dy) / (size * size)).exp();
                    if glow > 0.01 {
                        lit[i].0 += glow;
                        lit[i].1 = self.trail_color;
                    }
                }
                continue;
            }

            // Burst: each spark keeps the velocity it left with, minus gravity.
            let spark_age = age - rise;
            let fade = 1.0 - spark_age / life;
            for spark in 0..sparks as u64 {
                let angle = deterministic_unit(ctx.seed, shell.wrapping_mul(131), spark) * std::f32::consts::TAU;
                let power = 0.4 + 0.6 * deterministic_unit(ctx.seed, shell.wrapping_mul(577), spark);
                let vx = angle.cos() * self.spread * power;
                let vy = angle.sin() * self.spread * power;

                let x = column + vx * spark_age;
                let y = burst_height + vy * spark_age - 0.5 * self.gravity * spark_age * spark_age;

                let heat = palette(
                    &[(0.0, self.background), (COOLING[1], color), (COOLING[0], Pixel::new(255, 255, 255, 180))],
                    fade,
                );

                for i in 0..frame.len() {
                    let Some(cell) = self.grid.get(i) else { continue };
                    let rows = cell.rows.max(1);
                    let cell_height = cell.row as f32 / (rows - 1).max(1) as f32;
                    let dx = cell.column as f32 - x;
                    let dy = (cell_height - y) * rows as f32 / 4.0;
                    let glow = (-(dx * dx + dy * dy) / (size * size)).exp() * fade;
                    if glow > 0.01 {
                        lit[i].0 += glow;
                        lit[i].1 = heat;
                    }
                }
            }
        }

        for i in 0..frame.len() {
            let (amount, color) = lit[i];
            let mixed = if amount > 0.0 {
                scale_pixel(color, amount.min(1.0))
            } else {
                self.background
            };
            let _ = frame.set(i, scale_pixel(mixed, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "fireworks",
            "rate": self.rate,
            "sparks": self.sparks,
            "rise": self.rise_seconds,
            "burst_height": self.burst_height,
            "spread": self.spread,
            "gravity": self.gravity,
            "life": self.life_seconds,
            "size": self.size,
            "color_a": self.color_a,
            "color_b": self.color_b,
            "trail_color": self.trail_color,
            "background": self.background,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lighting_core::Rig;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 160, time_seconds, frame_index: 0, seed: 71, beat: 0.0 }
    }

    fn fireworks() -> Fireworks {
        Fireworks {
            grid: Rig::uniform(8, 20).logical_grid(),
            rate: 1.0,
            sparks: 12,
            rise_seconds: 0.7,
            burst_height: 0.75,
            spread: 0.8,
            gravity: 1.2,
            life_seconds: 1.6,
            size: 1.2,
            color_a: Pixel::new(255, 80, 0, 0),
            color_b: Pixel::new(0, 160, 255, 0),
            trail_color: Pixel::new(255, 200, 120, 0),
            background: Pixel::BLACK,
            intensity: 1.0,
        }
    }

    /// One shell at a time. At the default rate several are in the air at
    /// once, and any measurement of "how high is the light" then mixes a
    /// climbing shell with somebody else's falling sparks.
    fn solo() -> Fireworks {
        let mut effect = fireworks();
        effect.rate = 0.25; // a launch every 4s, against a 2.3s life
        effect
    }

    fn height_at(effect: &mut Fireworks, time: f64) -> f32 {
        let mut frame = Frame::black(160);
        effect.render(&ctx_at(time), &mut frame);
        mean_height(&frame)
    }

    fn lit_count(frame: &Frame) -> usize {
        frame.iter().filter(|p| p.r > 0 || p.g > 0 || p.b > 0).count()
    }

    /// Average height of the lit pixels, in rows, or NaN when nothing is lit.
    fn mean_height(frame: &Frame) -> f32 {
        let mut total = 0.0;
        let mut weight = 0.0;
        for i in 0..frame.len() {
            let p = frame.get(i).unwrap();
            let value = (p.r as u32 + p.g as u32 + p.b as u32) as f32;
            total += value * (i % 20) as f32;
            weight += value;
        }
        if weight == 0.0 {
            f32::NAN
        } else {
            total / weight
        }
    }

    #[test]
    fn a_shell_climbs_before_it_bursts() {
        let mut effect = solo();
        // Launch is at t = 4.0; both samples are inside its 0.7s climb.
        let low = height_at(&mut effect, 4.1);
        let high = height_at(&mut effect, 4.6);
        assert!(high > low, "the shell should have climbed: {low} -> {high}");
    }

    #[test]
    fn a_burst_covers_more_of_the_rig_than_the_shell_did() {
        let mut effect = solo();
        let mut climbing = Frame::black(160);
        let mut burst = Frame::black(160);
        effect.render(&ctx_at(4.5), &mut climbing);
        effect.render(&ctx_at(4.9), &mut burst);
        assert!(lit_count(&burst) > lit_count(&climbing));
    }

    #[test]
    fn sparks_fall_back_down() {
        // Gravity is what this effect exists for: late in a burst the sparks
        // must sit lower than they did just after it.
        let mut effect = solo();
        effect.gravity = 3.0;

        let just_after = height_at(&mut effect, 4.8);
        let later = height_at(&mut effect, 5.4);
        assert!(later < just_after, "sparks rose instead of falling: {just_after} -> {later}");
    }

    #[test]
    fn no_gravity_leaves_the_sparks_hanging() {
        let mut floating = solo();
        floating.gravity = 0.0;
        let mut falling = solo();
        falling.gravity = 4.0;

        assert!(height_at(&mut floating, 5.4) > height_at(&mut falling, 5.4));
    }

    #[test]
    fn a_faster_rate_puts_more_shells_in_the_air() {
        let mut sparse = fireworks();
        let mut busy = fireworks();
        busy.rate = 4.0;

        let mut sparse_frame = Frame::black(160);
        let mut busy_frame = Frame::black(160);
        sparse.render(&ctx_at(3.0), &mut sparse_frame);
        busy.render(&ctx_at(3.0), &mut busy_frame);

        assert!(lit_count(&busy_frame) > lit_count(&sparse_frame));
    }

    #[test]
    fn it_renders_the_same_frame_for_the_same_moment() {
        // No stored state: the same instant must always look the same, or a
        // rebuild mid-show would jump.
        let mut a = fireworks();
        let mut b = fireworks();
        let mut first = Frame::black(160);
        let mut second = Frame::black(160);
        a.render(&ctx_at(2.37), &mut first);
        b.render(&ctx_at(2.37), &mut second);
        assert_eq!(first, second);
    }
}
