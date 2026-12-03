use std::f32::consts::TAU;

use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::field;

/// Arms winding out of a point, turning.
///
/// A ring is a function of how far out a pixel is; a conic sweep is a function
/// of which way round it is. A spiral is what happens when one is added to the
/// other, and it is the one shape a rig cannot fake with either: the arms
/// appear to travel outward forever while only ever rotating.
pub struct Spiral {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// How many arms come out of the middle.
    pub arms: usize,
    /// How tightly they wind: 0 is a plain star of straight arms, higher
    /// values coil them in.
    pub twist: f32,
    /// How wide an arm is, as a fraction of the gap between two of them.
    pub thickness: f32,
    /// How far an arm fades out past its edge.
    pub softness: f32,
    /// Turns per second. Negative winds it the other way, which reads as the
    /// arms being pulled in rather than thrown out.
    pub speed: f32,
    pub center_x: f32,
    pub center_y: f32,
    pub aspect: f32,
    pub intensity: f32,
}

impl Effect for Spiral {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let aspect = self.aspect.max(1e-3);
        let arms = self.arms.max(1) as f32;
        let half_width = (self.thickness.clamp(0.0, 1.0) / 2.0).max(1e-4);
        let softness = self.softness.max(0.0);
        let spin = ctx.time_seconds as f32 * self.speed;

        for i in 0..frame.len() {
            let (x, y) = field::point(&self.grid, ctx, i);
            let (dx, dy) = ((x - self.center_x) * aspect, y - self.center_y);

            let radius = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
            let angle = dy.atan2(dx) / TAU;

            // The whole effect: how far round, plus how far out, in units of
            // one arm. Take the fractional part and every arm falls out at
            // once, wound as tightly as `twist` says.
            let phase = ((angle + radius * self.twist + spin) * arms).rem_euclid(1.0);
            let distance = phase.min(1.0 - phase);

            let lit = if distance <= half_width {
                1.0
            } else if softness > 0.0 {
                (1.0 - (distance - half_width) / softness).max(0.0)
            } else {
                0.0
            };

            let _ = frame.set(i, scale_pixel(lerp_pixel(self.background, self.color, lit), self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "spiral",
            "color": self.color,
            "background": self.background,
            "arms": self.arms,
            "twist": self.twist,
            "thickness": self.thickness,
            "softness": self.softness,
            "speed": self.speed,
            "center_x": self.center_x,
            "center_y": self.center_y,
            "aspect": self.aspect,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 21;

    fn grid() -> Vec<GridCell> {
        (0..SIZE)
            .flat_map(|column| (0..SIZE).map(move |row| GridCell { column, columns: SIZE, row, rows: SIZE }))
            .collect()
    }

    fn at(column: usize, row: usize) -> usize {
        column * SIZE + row
    }

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: SIZE * SIZE, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn spiral() -> Spiral {
        Spiral {
            grid: grid(),
            color: Pixel::new(255, 255, 255, 0),
            background: Pixel::BLACK,
            arms: 2,
            twist: 1.5,
            thickness: 0.3,
            softness: 0.1,
            speed: 0.2,
            center_x: 0.5,
            center_y: 0.5,
            aspect: 1.0,
            intensity: 1.0,
        }
    }

    fn render(effect: &mut Spiral, time: f64) -> Frame {
        let mut frame = Frame::black(SIZE * SIZE);
        effect.render(&ctx_at(time), &mut frame);
        frame
    }

    #[test]
    fn it_turns() {
        let mut effect = spiral();
        assert_ne!(render(&mut effect, 0.0), render(&mut effect, 1.0));
    }

    #[test]
    fn a_whole_turn_of_one_arm_comes_back_to_itself() {
        // Two arms, so half a turn already repeats the figure.
        let mut effect = spiral();
        let early = render(&mut effect, 0.0);
        let later = render(&mut effect, 2.5);
        for i in 0..SIZE * SIZE {
            let (a, b) = (early.get(i).unwrap(), later.get(i).unwrap());
            assert!((a.r as i16 - b.r as i16).abs() <= 2, "pixel {i}: {a:?} vs {b:?}");
        }
    }

    #[test]
    fn twist_is_what_makes_it_a_spiral_rather_than_a_star() {
        // With no twist the arms are straight, so two points on the same
        // spoke at different distances read the same. Winding them means the
        // outer one has moved round.
        let mut straight = spiral();
        straight.twist = 0.0;
        straight.speed = 0.0;
        let frame = render(&mut straight, 0.0);
        assert_eq!(frame.get(at(14, 10)).unwrap(), frame.get(at(20, 10)).unwrap());

        let mut wound = spiral();
        wound.twist = 3.0;
        wound.speed = 0.0;
        let frame = render(&mut wound, 0.0);
        assert_ne!(frame.get(at(14, 10)).unwrap(), frame.get(at(20, 10)).unwrap());
    }

    #[test]
    fn more_arms_means_more_arms_not_more_light() {
        // `thickness` is a fraction of the gap between two arms, so doubling
        // the arms does not double the lit area — it doubles how many times
        // you cross one going round. That is the invariant worth pinning:
        // the figure gets busier, not brighter.
        let crossings = |arms: usize| {
            let mut effect = spiral();
            effect.arms = arms;
            effect.speed = 0.0;
            let frame = render(&mut effect, 0.0);

            let mut edges = 0;
            let mut was_lit = false;
            for step in 0..120 {
                let angle = step as f32 / 120.0 * TAU;
                let column = (10.0 + 6.0 * angle.cos()).round() as usize;
                let row = (10.0 + 6.0 * angle.sin()).round() as usize;
                let lit = frame.get(at(column, row)).unwrap().r > 100;
                if lit && !was_lit {
                    edges += 1;
                }
                was_lit = lit;
            }
            edges
        };

        assert!(crossings(6) > crossings(2), "six arms: {}, two arms: {}", crossings(6), crossings(2));
    }

    #[test]
    fn a_thickness_of_zero_still_draws_something() {
        // Guard on the half-width: a thickness of zero must not divide by it
        // and blank the rig.
        let mut effect = spiral();
        effect.thickness = 0.0;
        effect.softness = 0.05;
        let frame = render(&mut effect, 0.0);
        assert!((0..SIZE * SIZE).any(|i| frame.get(i).unwrap().r > 0), "the spiral vanished");
    }
}
