use std::f32::consts::TAU;

use lighting_core::{Frame, GridCell, Pixel};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// How a ramp is laid over the rig.
///
/// The ramp itself never changes — two colors and a position between them.
/// What changes is where a pixel reads its position from, and that is the
/// difference between a wash sliding across the room and one blowing out of a
/// point in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ramp {
    /// Straight bands, square to whatever angle it is turned to.
    Bands,
    /// Rings out of the center point: `start` at the middle, `end` at the
    /// farthest corner.
    Rings,
    /// Around the center like a clock hand — the color wheel swept through a
    /// full turn. With a speed, this is the one that spins.
    Sweep,
    /// Rings again, but square-on: the ramp is measured in steps sideways plus
    /// steps up, so it grows as a diamond rather than a circle.
    Diamond,
    /// By the brightness of the shape it colours: its dim light takes
    /// `start`, its bright light `end` — a white flame painted this way burns
    /// red at the edges and yellow in the core. On its own, with no shape to
    /// read, it lies as bands.
    Brightness,
}

/// A color ramp over the rig, at any angle, optionally sweeping.
///
/// At `speed` 0 this is a fixed wash — the safe background. Wind the speed up
/// and the same ramp travels, which is a different thing from `wipe` (a single
/// edge crossing once per cycle) and from `rainbow` (the whole color wheel
/// rather than two colors you choose).
pub struct Gradient {
    /// The rig's real 2D layout. A ramp at an angle is a function of where a
    /// pixel is in the room, not of how far along a wire it sits, so this
    /// effect reads the grid directly. Empty falls back to one long line.
    pub grid: Vec<GridCell>,
    pub ramp: Ramp,
    /// Which way the ramp runs, in degrees clockwise from left-to-right. 90
    /// runs it up the bars; on a swept ramp it is where the seam sits.
    pub angle_degrees: f32,
    /// Where a ring, swept or diamond ramp comes from, in [0.0, 1.0]
    /// across the rig and up a bar. A linear ramp pivots around it.
    pub center_x: f32,
    pub center_y: f32,
    pub start: Pixel,
    pub end: Pixel,
    /// How fast the ramp sweeps, in full ramps per second. Negative sweeps the
    /// other way; 0 holds it still.
    pub speed: f32,
    /// How many times the ramp repeats across the rig. Above 1 it tiles, which
    /// is what makes a gradient usable on a wide rig instead of one slow wash.
    pub repeat: f32,
    /// Where the ramp starts, in [0.0, 1.0] of one repeat. With a speed set,
    /// this is the phase it sweeps from.
    pub offset: f32,
    /// Mirrors every other repeat so tiles meet end-to-end instead of snapping
    /// back from `end` to `start` at each seam.
    pub ping_pong: bool,
    pub intensity: f32,
}

impl Gradient {
    /// Where a pixel sits in the rig, in [0.0, 1.0] across and up. Without a
    /// layout there is only the one line, so everything sits at mid height.
    fn point(&self, ctx: &RenderContext, index: usize) -> (f32, f32) {
        match self.grid.get(index) {
            Some(cell) => (
                if cell.columns > 1 { cell.column as f32 / (cell.columns - 1) as f32 } else { 0.5 },
                if cell.rows > 1 { cell.row as f32 / (cell.rows - 1) as f32 } else { 0.5 },
            ),
            None => {
                let span = ctx.total_pixels.max(1);
                (if span > 1 { index as f32 / (span - 1) as f32 } else { 0.0 }, 0.5)
            }
        }
    }

    /// The corners of the space the ramp has to cover. A flat rig with no
    /// layout has only two, and normalizing against a square it never reaches
    /// would leave the ramp unfinished at the ends.
    fn corners(&self) -> [(f32, f32); 4] {
        if self.grid.is_empty() {
            [(0.0, 0.5), (1.0, 0.5), (0.0, 0.5), (1.0, 0.5)]
        } else {
            [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
        }
    }
}

impl Gradient {
    /// Draws the ramp; `light` is the shape it colours, when there is one.
    fn draw(&self, ctx: &RenderContext, light: Option<&Frame>, frame: &mut Frame) {
        let repeat = self.repeat.max(1e-4);
        let travel = ctx.time_seconds as f32 * self.speed;

        let turn = self.angle_degrees.to_radians();
        let (sin, cos) = turn.sin_cos();
        // Turning the rig under the ramp rather than the ramp over the rig:
        // every ramp then reads its position off the same pair of numbers.
        let rotate = |x: f32, y: f32| {
            let (dx, dy) = (x - self.center_x, y - self.center_y);
            (dx * cos + dy * sin, -dx * sin + dy * cos)
        };

        // What counts as the far end, so `end` lands there whatever the angle
        // and wherever the center was put.
        let mut reach: f32 = 1e-4;
        for (x, y) in self.corners() {
            let (rx, ry) = rotate(x, y);
            reach = reach.max(match self.ramp {
                Ramp::Bands | Ramp::Brightness => rx.abs() * 2.0,
                Ramp::Rings => (rx * rx + ry * ry).sqrt(),
                Ramp::Diamond => rx.abs() + ry.abs(),
                Ramp::Sweep => 1.0,
            });
        }

        for i in 0..frame.len() {
            let (x, y) = self.point(ctx, i);
            let (rx, ry) = rotate(x, y);

            let position = match (self.ramp, light.and_then(|l| l.get(i))) {
                (Ramp::Brightness, Some(lit)) => lit.r.max(lit.g).max(lit.b).max(lit.w) as f32 / 255.0,
                (Ramp::Bands | Ramp::Brightness, _) => 0.5 + rx / reach,
                (Ramp::Rings, _) => (rx * rx + ry * ry).sqrt() / reach,
                (Ramp::Diamond, _) => (rx.abs() + ry.abs()) / reach,
                (Ramp::Sweep, _) => (ry.atan2(rx) / TAU).rem_euclid(1.0),
            };

            let scaled = position * repeat + self.offset + travel;
            let mut tile = scaled.div_euclid(1.0);
            let mut t = scaled - tile;

            // The far end of the rig lands exactly on a tile boundary.
            // Wrapping it would snap that last pixel back to `start`, so a
            // plain one-ramp gradient would end on the wrong color. There is
            // no next tile out there, so close the current one instead. An
            // swept ramp is the exception: it really does meet itself.
            if t == 0.0 && scaled > 0.0 && position >= 1.0 && self.ramp != Ramp::Sweep {
                t = 1.0;
                tile -= 1.0;
            }

            if self.ping_pong && tile.rem_euclid(2.0) >= 1.0 {
                t = 1.0 - t;
            }

            let _ = frame.set(i, scale_pixel(lerp_pixel(self.start, self.end, t), self.intensity));
        }
    }

}

impl Effect for Gradient {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        self.draw(ctx, None, frame);
    }

    fn render_lit(&mut self, ctx: &RenderContext, light: &Frame, frame: &mut Frame) {
        self.draw(ctx, Some(light), frame);
    }

    fn lays_by_brightness(&self) -> bool {
        self.ramp == Ramp::Brightness
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "gradient",
            "ramp": self.ramp,
            "angle": self.angle_degrees,
            "center_x": self.center_x,
            "center_y": self.center_y,
            "start": self.start,
            "end": self.end,
            "speed": self.speed,
            "repeat": self.repeat,
            "offset": self.offset,
            "ping_pong": self.ping_pong,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx(total_pixels: usize) -> RenderContext {
        ctx_at(total_pixels, 0.0)
    }

    fn ctx_at(total_pixels: usize, time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels, time_seconds, frame_index: 0, seed: 0 }
    }

    fn gradient() -> Gradient {
        Gradient {
            grid: Vec::new(),
            ramp: Ramp::Bands,
            angle_degrees: 0.0,
            center_x: 0.5,
            center_y: 0.5,
            start: Pixel::new(255, 0, 0, 0),
            end: Pixel::new(0, 0, 255, 0),
            speed: 0.0,
            repeat: 1.0,
            offset: 0.0,
            ping_pong: false,
            intensity: 1.0,
        }
    }

    /// `columns` bars of `rows` pixels each - a stand-in for a real pixel-bar rig.
    fn grid(columns: usize, rows: usize) -> Vec<GridCell> {
        (0..columns)
            .flat_map(|column| (0..rows).map(move |row| GridCell { column, columns, row, rows }))
            .collect()
    }

    #[test]
    fn runs_from_start_to_end_across_the_rig() {
        let mut effect = gradient();
        let mut frame = Frame::black(11);
        effect.render(&ctx(11), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(255, 0, 0, 0));
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(0, 0, 255, 0));
    }

    #[test]
    fn repeating_tiles_the_ramp() {
        let mut effect = gradient();
        effect.repeat = 2.0;
        let mut frame = Frame::black(11);
        effect.render(&ctx(11), &mut frame);
        // Halfway along the rig is the start of the second tile.
        assert_eq!(*frame.get(5).unwrap(), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn ping_pong_mirrors_alternate_tiles_so_the_seam_matches() {
        let mut effect = gradient();
        effect.repeat = 2.0;
        effect.ping_pong = true;
        let mut frame = Frame::black(11);
        effect.render(&ctx(11), &mut frame);
        // The second tile runs backwards, so the middle stays on `end`.
        assert_eq!(*frame.get(5).unwrap(), Pixel::new(0, 0, 255, 0));
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn offset_slides_the_ramp_along() {
        let mut effect = gradient();
        effect.offset = 0.5;
        let mut frame = Frame::black(11);
        effect.render(&ctx(11), &mut frame);
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.b > 100 && pixel.r > 100, "a half-offset start should land mid-ramp, got {pixel:?}");
    }

    #[test]
    fn a_speed_of_zero_holds_the_ramp_still() {
        let mut effect = gradient();
        let mut early = Frame::black(41);
        let mut late = Frame::black(41);
        effect.render(&ctx_at(41, 0.0), &mut early);
        effect.render(&ctx_at(41, 9.0), &mut late);
        assert_eq!(early, late);
    }

    #[test]
    fn the_ramp_sweeps_along_the_rig() {
        // A quarter of a ramp per second: after one second, what was a quarter
        // of the way along is now at the start.
        let mut effect = gradient();
        effect.speed = 0.25;

        let mut at_zero = Frame::black(41);
        let mut later = Frame::black(41);
        effect.render(&ctx_at(41, 0.0), &mut at_zero);
        effect.render(&ctx_at(41, 1.0), &mut later);

        assert_eq!(later.get(0).unwrap(), at_zero.get(10).unwrap(), "the ramp did not travel a quarter rig");
        assert_eq!(later.get(20).unwrap(), at_zero.get(30).unwrap());
    }

    #[test]
    fn a_negative_speed_sweeps_the_other_way() {
        let mut forward = gradient();
        forward.speed = 0.25;
        let mut backward = gradient();
        backward.speed = -0.25;

        let mut forward_frame = Frame::black(41);
        let mut backward_frame = Frame::black(41);
        let mut still_frame = Frame::black(41);
        forward.render(&ctx_at(41, 1.0), &mut forward_frame);
        backward.render(&ctx_at(41, 1.0), &mut backward_frame);
        gradient().render(&ctx_at(41, 0.0), &mut still_frame);

        assert_ne!(forward_frame, backward_frame);
        // The ramp has slid a quarter rig each way: what sat at the start is
        // now a quarter along going backward, and vice versa going forward.
        assert_eq!(backward_frame.get(10).unwrap(), still_frame.get(0).unwrap());
        assert_eq!(forward_frame.get(0).unwrap(), still_frame.get(10).unwrap());
    }

    #[test]
    fn sweeping_a_ping_pong_ramp_never_snaps_back() {
        // Mirrored tiles meet end to end, so a sweeping ramp has no seam to
        // jump at - neighbouring pixels stay close in color all the way round.
        let mut effect = gradient();
        effect.speed = 0.5;
        effect.ping_pong = true;

        for step in 0..20 {
            let mut frame = Frame::black(41);
            effect.render(&ctx_at(41, step as f64 * 0.1), &mut frame);
            for i in 0..40 {
                let a = frame.get(i).unwrap();
                let b = frame.get(i + 1).unwrap();
                let jump = (a.r as i16 - b.r as i16).abs();
                assert!(jump < 30, "a seam appeared between {i} and {} at step {step}: {jump}", i + 1);
            }
        }
    }

    #[test]
    fn half_a_turn_runs_the_ramp_the_other_way() {
        let mut effect = gradient();
        effect.angle_degrees = 180.0;
        let mut frame = Frame::black(11);
        effect.render(&ctx(11), &mut frame);
        // Both ends stay pure: turning it must not leave the far end one step
        // short of `start`, which is what the tile-closing case guards.
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 255, 0));
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn a_quarter_turn_runs_the_ramp_up_the_bars() {
        let mut effect = gradient();
        effect.grid = grid(4, 5);
        effect.angle_degrees = 90.0;
        let mut frame = Frame::black(20);
        effect.render(&ctx(20), &mut frame);

        for column in 0..4 {
            assert_eq!(*frame.get(column * 5).unwrap(), effect.start, "column {column} should start the ramp at its foot");
            assert_eq!(*frame.get(column * 5 + 4).unwrap(), effect.end, "column {column} should close the ramp at its tip");
        }
    }

    #[test]
    fn an_angle_is_a_full_circle_of_them() {
        // 450 degrees is a quarter turn again: the control wraps rather than
        // clamping, so spinning past the top is not a dead zone.
        let mut wrapped = gradient();
        wrapped.grid = grid(4, 5);
        wrapped.angle_degrees = 450.0;
        let mut quarter = gradient();
        quarter.grid = grid(4, 5);
        quarter.angle_degrees = 90.0;

        let mut wrapped_frame = Frame::black(20);
        let mut quarter_frame = Frame::black(20);
        wrapped.render(&ctx(20), &mut wrapped_frame);
        quarter.render(&ctx(20), &mut quarter_frame);
        // Turning that far accumulates float error, so the two agree to within
        // a single step of one channel rather than exactly.
        for i in 0..20 {
            let (a, b) = (wrapped_frame.get(i).unwrap(), quarter_frame.get(i).unwrap());
            assert!((a.r as i16 - b.r as i16).abs() <= 1 && (a.b as i16 - b.b as i16).abs() <= 1, "pixel {i}: {a:?} vs {b:?}");
        }
    }

    #[test]
    fn a_diagonal_ramp_still_reaches_both_colors() {
        // The ramp is measured against how far the rig actually stretches at
        // this angle, so a corner-to-corner ramp is a whole ramp, not the
        // middle two thirds of one.
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.angle_degrees = 45.0;
        let mut frame = Frame::black(81);
        effect.render(&ctx(81), &mut frame);

        assert_eq!(*frame.get(0).unwrap(), effect.start, "the near corner should be the start of the ramp");
        assert_eq!(*frame.get(80).unwrap(), effect.end, "the far corner should be the end of it");
    }

    #[test]
    fn radial_puts_the_start_at_the_center_and_the_end_at_the_corners() {
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.ramp = Ramp::Rings;
        let mut frame = Frame::black(81);
        effect.render(&ctx(81), &mut frame);

        // Middle column, middle row.
        assert_eq!(*frame.get(4 * 9 + 4).unwrap(), effect.start);
        for corner in [0, 8, 72, 80] {
            assert_eq!(*frame.get(corner).unwrap(), effect.end, "corner {corner}");
        }
    }

    #[test]
    fn radial_is_the_same_distance_in_every_direction() {
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.ramp = Ramp::Rings;
        let mut frame = Frame::black(81);
        effect.render(&ctx(81), &mut frame);

        // Two pixels the same distance out from the middle, one sideways and
        // one up, have to read the same color - that is what makes it a ring
        // rather than a band.
        assert_eq!(frame.get(2 * 9 + 4).unwrap(), frame.get(4 * 9 + 2).unwrap());
    }

    #[test]
    fn a_diamond_measures_sideways_plus_upward_where_a_ring_measures_straight_across() {
        let mut ring = gradient();
        ring.grid = grid(9, 9);
        ring.ramp = Ramp::Rings;
        let mut diamond = gradient();
        diamond.grid = grid(9, 9);
        diamond.ramp = Ramp::Diamond;

        let mut ring_frame = Frame::black(81);
        let mut diamond_frame = Frame::black(81);
        ring.render(&ctx(81), &mut ring_frame);
        diamond.render(&ctx(81), &mut diamond_frame);

        // Half the rig straight out sideways, and a quarter out in each of the
        // two directions at once: the same number of steps if you count them
        // sideways plus upward, further out if you measure straight across.
        let sideways = 8 * 9 + 4;
        let corner_ward = 6 * 9 + 6;
        assert_eq!(
            diamond_frame.get(sideways).unwrap(),
            diamond_frame.get(corner_ward).unwrap(),
            "a diamond should put both on the same ring"
        );
        assert!(
            ring_frame.get(sideways).unwrap().b > ring_frame.get(corner_ward).unwrap().b,
            "a ring should have the sideways one further along"
        );
    }

    #[test]
    fn angular_sweeps_the_ramp_once_around_the_center() {
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.ramp = Ramp::Sweep;
        let mut frame = Frame::black(81);
        effect.render(&ctx(81), &mut frame);

        // The seam sits straight out to the right of the center; the opposite
        // side is half a turn round, so it reads mid-ramp.
        let right = *frame.get(8 * 9 + 4).unwrap();
        let left = *frame.get(4).unwrap();
        assert!(right.r > 200 && right.b < 55, "the seam should sit at the start color, got {right:?}");
        assert!(left.b > 100 && left.r > 100, "half a turn round should be mid-ramp, got {left:?}");
    }

    #[test]
    fn a_spinning_angular_ramp_comes_back_to_itself() {
        // One full ramp per second on a shape that closes on itself: a second
        // later the rig is exactly where it started.
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.ramp = Ramp::Sweep;
        effect.speed = 1.0;

        let mut early = Frame::black(81);
        let mut later = Frame::black(81);
        effect.render(&ctx_at(81, 0.0), &mut early);
        effect.render(&ctx_at(81, 1.0), &mut later);
        assert_eq!(early, later);
    }

    #[test]
    fn moving_the_center_moves_where_the_rings_come_from() {
        let mut effect = gradient();
        effect.grid = grid(9, 9);
        effect.ramp = Ramp::Rings;
        effect.center_x = 0.0;
        effect.center_y = 0.0;
        let mut frame = Frame::black(81);
        effect.render(&ctx(81), &mut frame);

        assert_eq!(*frame.get(0).unwrap(), effect.start, "the ramp should now start in that corner");
        assert_eq!(*frame.get(80).unwrap(), effect.end, "and end at the far one");
    }
}
