use std::f32::consts::TAU;

use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::field;

/// Lights going round a point.
///
/// `shape` turns a figure about its center, which moves every part of it at
/// once. This moves a *thing* along a path instead: one or more dots circling,
/// each trailing behind itself. It is the brick for anything that orbits,
/// swings or sweeps round — a rotating beacon, a carousel, planets.
pub struct Orbit {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// How many dots share the circle, spaced evenly around it.
    pub count: usize,
    /// How far out they run, in [0.0, 1.0] of the half-diagonal of the rig.
    pub radius: f32,
    /// How big each dot is, in the same units.
    pub size: f32,
    /// How far the trail reaches behind a dot, in turns. 0 is a bare dot.
    pub tail: f32,
    /// Turns per second. Negative goes the other way.
    pub speed: f32,
    /// Where they start, in turns.
    pub phase: f32,
    pub center_x: f32,
    pub center_y: f32,
    /// Squashes the circle along the rig. A rig is wider than it is tall, so
    /// the path that looks round in the room is rarely round in the grid.
    pub aspect: f32,
    pub intensity: f32,
}

impl Orbit {
    /// How lit a point is, given where it sits relative to the center.
    fn brightness(&self, dx: f32, dy: f32, head: f32) -> f32 {
        let count = self.count.max(1);
        let size = self.size.max(1e-4);
        let tail = self.tail.max(0.0);

        let radius = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
        let angle = dy.atan2(dx) / TAU;

        let mut best: f32 = 0.0;
        for index in 0..count {
            let dot = head + index as f32 / count as f32;

            // How far behind this dot the point sits, going round the circle:
            // always forward, so a trail never leaks out in front.
            let behind = (dot - angle).rem_euclid(1.0);

            // Distance to the dot itself, as the crow flies across the ring:
            // out from the circle, and along it.
            let along = behind.min(1.0 - behind) * TAU * self.radius.max(1e-4) / std::f32::consts::SQRT_2;
            let across = radius - self.radius;
            let distance = (along * along + across * across).sqrt();

            let head_light = (1.0 - distance / size).clamp(0.0, 1.0);

            // The trail: only along the ring behind the dot, and only for
            // points that are on the ring in the first place.
            let trail_light = if tail > 0.0 && behind <= tail {
                let fade = 1.0 - behind / tail;
                let ring = (1.0 - (across.abs() / size)).clamp(0.0, 1.0);
                fade * ring
            } else {
                0.0
            };

            best = best.max(head_light).max(trail_light);
        }

        best
    }
}

impl Effect for Orbit {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let aspect = self.aspect.max(1e-3);
        let head = self.phase + ctx.time_seconds as f32 * self.speed;

        for i in 0..frame.len() {
            let (x, y) = field::point(&self.grid, ctx, i);
            let (dx, dy) = ((x - self.center_x) * aspect, y - self.center_y);

            let lit = self.brightness(dx, dy, head);
            let _ = frame.set(i, scale_pixel(lerp_pixel(self.background, self.color, lit), self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "orbit",
            "color": self.color,
            "background": self.background,
            "count": self.count,
            "radius": self.radius,
            "size": self.size,
            "tail": self.tail,
            "speed": self.speed,
            "phase": self.phase,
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

    fn orbit() -> Orbit {
        Orbit {
            grid: grid(),
            color: Pixel::new(255, 255, 255, 0),
            background: Pixel::BLACK,
            count: 1,
            radius: 0.25,
            size: 0.08,
            tail: 0.0,
            speed: 0.25,
            phase: 0.0,
            center_x: 0.5,
            center_y: 0.5,
            aspect: 1.0,
            intensity: 1.0,
        }
    }

    fn render(effect: &mut Orbit, time: f64) -> Frame {
        let mut frame = Frame::black(SIZE * SIZE);
        effect.render(&ctx_at(time), &mut frame);
        frame
    }

    /// Where the light is, as the brightest pixel.
    fn brightest(frame: &Frame) -> (usize, usize) {
        let mut best = (0usize, 0u8);
        for i in 0..SIZE * SIZE {
            let value = frame.get(i).unwrap().r;
            if value > best.1 {
                best = (i, value);
            }
        }
        (best.0 / SIZE, best.0 % SIZE)
    }

    #[test]
    fn a_dot_starts_out_to_one_side_and_goes_round() {
        let mut effect = orbit();

        // Phase 0 is straight out along the rig from the center.
        let (column, row) = brightest(&render(&mut effect, 0.0));
        assert!(column > 10, "should start to the right of center, got column {column}");
        assert_eq!(row, 10, "and level with it, got row {row}");

        // A quarter turn later it is above the center instead.
        let (column, row) = brightest(&render(&mut effect, 1.0));
        assert_eq!(column, 10, "a quarter turn should put it over the center, got column {column}");
        assert!(row > 10, "and above it, got row {row}");
    }

    #[test]
    fn a_full_turn_comes_back_to_the_start() {
        let mut effect = orbit();
        assert_eq!(render(&mut effect, 0.0), render(&mut effect, 4.0));
    }

    #[test]
    fn the_middle_stays_dark() {
        // What makes it an orbit rather than a glow: the center is not lit.
        let mut effect = orbit();
        let frame = render(&mut effect, 0.0);
        assert_eq!(*frame.get(at(10, 10)).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn several_dots_are_spaced_around_the_circle() {
        let mut effect = orbit();
        effect.count = 2;
        let frame = render(&mut effect, 0.0);

        // Two dots half a turn apart: both sides of the center are lit.
        assert!(frame.get(at(15, 10)).unwrap().r > 0, "the first dot is missing");
        assert!(frame.get(at(5, 10)).unwrap().r > 0, "the second dot is missing");
    }

    #[test]
    fn a_tail_falls_behind_the_dot_and_not_in_front_of_it() {
        let mut effect = orbit();
        effect.tail = 0.25;
        let frame = render(&mut effect, 0.0);

        // The dot sits to the right, going anticlockwise, so its trail runs
        // below it and the way ahead stays dark.
        let behind = frame.get(at(15, 5)).unwrap().r;
        let ahead = frame.get(at(15, 15)).unwrap().r;
        assert!(behind > 0, "no trail behind the dot");
        assert!(behind > ahead, "the trail is running the wrong way: {behind} behind, {ahead} ahead");
    }
}
