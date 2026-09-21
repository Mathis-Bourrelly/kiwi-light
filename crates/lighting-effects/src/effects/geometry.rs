use std::f32::consts::{PI, TAU};

use lighting_core::{Frame, GridCell, Pixel};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;

/// Which figure is drawn on the rig.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShapeKind {
    /// A single straight stroke through its center, `size` long each way, at
    /// whatever angle it is turned to. The one to stack several of, each
    /// placed and turning on its own.
    Line,
    /// Spokes radiating from the center: the asterisk, the cross, the single
    /// sweeping hand. `points` is how many spokes.
    Star,
    /// The outline of a regular polygon — triangle, square, hexagon.
    Polygon,
    /// A plain circle outline. Rotating one changes nothing, which is exactly
    /// why it is the shape to reach for when you want a halo to sit still.
    Ring,
}

/// A geometric figure drawn across the rig's real 2D layout, turning.
///
/// (The file is `geometry.rs` rather than `shape.rs` because the crate root
/// already has a `shape` module, and that one is about waveform shapes.)
///
/// Every other effect here is a function of *one* position — along the rig, or
/// up a bar. This one is a function of two, which is what a shape needs: the
/// rig is a grid of columns and rows (docs section 59-60), and a star spinning
/// on it is not something a 1D effect can approximate.
pub struct Shape {
    pub grid: Vec<GridCell>,
    pub kind: ShapeKind,
    pub color: Pixel,
    /// What shows where the figure is not.
    pub background: Pixel,
    /// Spokes for a star, sides for a polygon. Ignored by a ring.
    pub points: usize,
    /// Radius, in [0.0, 1.0] of the half-diagonal of the rig.
    pub size: f32,
    /// Line width, in the same units.
    pub thickness: f32,
    /// How far the line fades out past its edge. 0 is a hard edge.
    pub softness: f32,
    /// Turns per second. Negative spins the other way.
    pub speed: f32,
    /// Where it starts, in turns — a quarter turn on a four-point star is the
    /// difference between a `+` and a `×`.
    pub rotation: f32,
    /// Where the figure sits, in [0.0, 1.0] across the rig and up a column.
    pub center_x: f32,
    pub center_y: f32,
    /// How fast the figure travels from there, in rigs per second across and
    /// up. Turning on the spot is only half of what a figure does; a star that
    /// crosses the rig while it spins is the other half, and stacking two of
    /// them going opposite ways is a whole look on its own.
    pub drift_x: f32,
    pub drift_y: f32,
    /// Whether a figure leaving one side comes back in the other. Off, it
    /// travels away and stays gone, which is what you want for something that
    /// makes one pass and leaves.
    pub wrap: bool,
    /// Squashes the figure along the rig: 1.0 is round in grid space. A rig is
    /// far wider than it is tall, so the shape that looks right in the room is
    /// rarely the one that is round in the grid.
    pub aspect: f32,
    pub intensity: f32,
}

impl Shape {
    /// Distance from this point to the figure's line, in grid units. Negative
    /// is not meaningful here — only how far off the line a pixel sits.
    fn distance(&self, radius: f32, angle: f32) -> f32 {
        match self.kind {
            ShapeKind::Ring => (radius - self.size).abs(),
            ShapeKind::Line => {
                // Distance to a segment: straight across while alongside it,
                // and to the nearer end once past it, which rounds the ends
                // instead of letting the stroke run on forever.
                let along = radius * angle.cos();
                let across = (radius * angle.sin()).abs();
                let overshoot = along.abs() - self.size;
                if overshoot <= 0.0 {
                    across
                } else {
                    (across * across + overshoot * overshoot).sqrt()
                }
            }
            ShapeKind::Star => {
                let arms = self.points.max(1) as f32;
                let sector = TAU / arms;
                let within = angle.rem_euclid(sector);
                let off_axis = within.min(sector - within);

                // Perpendicular distance to the nearest spoke. Beyond the
                // star's radius the spoke has ended, so the distance is
                // measured to its tip instead — otherwise the arms would run
                // on to the edge of the rig.
                let perpendicular = radius * off_axis.sin();
                if radius <= self.size {
                    perpendicular
                } else {
                    perpendicular.max(radius - self.size)
                }
            }
            ShapeKind::Polygon => {
                let sides = self.points.max(3) as f32;
                let sector = TAU / sides;
                // A regular polygon is a circle whose radius breathes with the
                // angle: shortest at the middle of each edge, longest at a
                // corner.
                let within = angle.rem_euclid(sector) - sector / 2.0;
                let edge_radius = self.size * (PI / sides).cos() / within.cos().max(1e-3);
                (radius - edge_radius).abs()
            }
        }
    }
}

/// The shortest way from one point to another on a rig that joins up with
/// itself: never further than half a rig, in either direction.
fn wrap_delta(delta: f32) -> f32 {
    (delta + 0.5).rem_euclid(1.0) - 0.5
}

impl Effect for Shape {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let half_width = (self.thickness / 2.0).max(0.0);
        let softness = self.softness.max(0.0);
        let aspect = self.aspect.max(1e-3);
        let time = ctx.time_seconds as f32;
        let spin = (self.rotation + time * self.speed) * TAU;
        let (center_x, center_y) = (self.center_x + time * self.drift_x, self.center_y + time * self.drift_y);

        for i in 0..frame.len() {
            let Some(cell) = self.grid.get(i) else { continue };

            let x = if cell.columns > 1 { cell.column as f32 / (cell.columns - 1) as f32 } else { 0.5 };
            let y = if cell.rows > 1 { cell.row as f32 / (cell.rows - 1) as f32 } else { 0.5 };
            let (mut dx, mut dy) = (x - center_x, y - center_y);

            // Wrapping measures the distance the short way round the rig, so a
            // figure crossing the edge is drawn on both sides at once instead
            // of vanishing and popping back.
            if self.wrap {
                dx = wrap_delta(dx);
                dy = wrap_delta(dy);
            }

            dx *= aspect;

            // Normalized the same way `circle` does, so a size of 1.0 means the
            // same reach in both effects.
            let radius = (dx * dx + dy * dy).sqrt() / std::f32::consts::SQRT_2;
            let angle = dy.atan2(dx) - spin;

            let distance = self.distance(radius, angle);
            let brightness = if distance <= half_width {
                1.0
            } else if softness > 0.0 {
                (1.0 - (distance - half_width) / softness).max(0.0)
            } else {
                0.0
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "shape",
            "kind": self.kind,
            "color": self.color,
            "background": self.background,
            "points": self.points,
            "size": self.size,
            "thickness": self.thickness,
            "softness": self.softness,
            "speed": self.speed,
            "rotation": self.rotation,
            "center_x": self.center_x,
            "center_y": self.center_y,
            "drift_x": self.drift_x,
            "drift_y": self.drift_y,
            "wrap": self.wrap,
            "aspect": self.aspect,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const COLUMNS: usize = 21;
    const ROWS: usize = 21;

    fn grid() -> Vec<GridCell> {
        (0..COLUMNS)
            .flat_map(|column| (0..ROWS).map(move |row| GridCell { column, columns: COLUMNS, row, rows: ROWS }))
            .collect()
    }

    fn index(column: usize, row: usize) -> usize {
        column * ROWS + row
    }

    fn shape(kind: ShapeKind, points: usize) -> Shape {
        Shape {
            grid: grid(),
            kind,
            color: Pixel::new(255, 255, 255, 0),
            background: Pixel::BLACK,
            points,
            size: 0.5,
            thickness: 0.06,
            softness: 0.0,
            speed: 0.0,
            rotation: 0.0,
            center_x: 0.5,
            center_y: 0.5,
            drift_x: 0.0,
            drift_y: 0.0,
            wrap: false,
            aspect: 1.0,
            intensity: 1.0,
        }
    }

    fn render(effect: &mut Shape, time_seconds: f64) -> Frame {
        let ctx = RenderContext { total_pixels: COLUMNS * ROWS, time_seconds, frame_index: 0, seed: 0 };
        let mut frame = Frame::black(COLUMNS * ROWS);
        effect.render(&ctx, &mut frame);
        frame
    }

    fn lit(frame: &Frame, column: usize, row: usize) -> bool {
        frame.get(index(column, row)).unwrap().r > 0
    }

    #[test]
    fn a_four_point_star_lights_a_cross_through_the_center() {
        let frame = render(&mut shape(ShapeKind::Star, 4), 0.0);

        assert!(lit(&frame, 10, 10), "the center belongs to every arm");
        assert!(lit(&frame, 14, 10), "arm to the right");
        assert!(lit(&frame, 6, 10), "arm to the left");
        assert!(lit(&frame, 10, 14), "arm upward");
        assert!(lit(&frame, 10, 6), "arm downward");
        assert!(!lit(&frame, 14, 14), "but not the diagonals");
    }

    #[test]
    fn an_eighth_of_a_turn_swings_a_cross_onto_its_diagonals() {
        let mut effect = shape(ShapeKind::Star, 4);
        effect.rotation = 0.125;
        let frame = render(&mut effect, 0.0);

        assert!(lit(&frame, 14, 14), "the arms should now point into the corners");
        assert!(!lit(&frame, 14, 10), "and no longer straight across");
    }

    #[test]
    fn a_turning_star_is_somewhere_else_a_moment_later() {
        let mut effect = shape(ShapeKind::Star, 4);
        effect.speed = 0.125;

        let at_rest = render(&mut effect, 0.0);
        let a_moment_later = render(&mut effect, 1.0);
        assert!(!at_rest.iter().eq(a_moment_later.iter()), "a quarter turn should change the picture");

        let full_turn = render(&mut effect, 8.0);
        assert!(at_rest.iter().eq(full_turn.iter()), "a whole turn should land back where it started");
    }

    #[test]
    fn the_arms_stop_at_the_stars_size() {
        let mut effect = shape(ShapeKind::Star, 4);
        effect.size = 0.2;
        let frame = render(&mut effect, 0.0);

        assert!(lit(&frame, 11, 10), "just outside the center, along an arm");
        assert!(!lit(&frame, 20, 10), "the far edge is past the star's reach");
    }

    #[test]
    fn a_six_point_star_is_the_asterisk() {
        let frame = render(&mut shape(ShapeKind::Star, 6), 0.0);
        let arms = (0..COLUMNS).filter(|column| lit(&frame, *column, 10)).count();
        assert!(arms > 0);

        // Count the lit pixels around a circle at mid-radius: six spokes
        // crossing it, and nothing in between.
        let radius = 6.0_f32;
        let crossings = (0..360)
            .map(|degree| {
                let angle = (degree as f32).to_radians();
                let column = (10.0 + radius * angle.cos()).round() as usize;
                let row = (10.0 + radius * angle.sin()).round() as usize;
                lit(&frame, column, row)
            })
            .collect::<Vec<_>>();
        let groups = crossings.windows(2).filter(|pair| pair[0] && !pair[1]).count();
        assert_eq!(groups, 6, "six arms should cross the circle six times");
    }

    #[test]
    fn a_ring_is_lit_at_its_radius_and_dark_either_side() {
        let mut effect = shape(ShapeKind::Ring, 0);
        // A size of 0.5 reaches the corners of the grid, so a ring that has to
        // cross the middle row has to be smaller than that.
        effect.size = 0.25;
        let frame = render(&mut effect, 0.0);

        assert!(!lit(&frame, 10, 10), "a ring is hollow");
        // A quarter of the half-diagonal, on a 21x21 grid, lands near x = 0.85.
        let lit_columns: Vec<usize> = (10..COLUMNS).filter(|column| lit(&frame, *column, 10)).collect();
        assert!(!lit_columns.is_empty(), "the ring should cross the middle row");
        assert!(lit_columns.iter().all(|column| *column > 13), "and out near the edge: {lit_columns:?}");
    }

    #[test]
    fn a_polygon_is_an_outline_not_a_disc() {
        let mut effect = shape(ShapeKind::Polygon, 4);
        effect.size = 0.25;
        effect.thickness = 0.05;
        let frame = render(&mut effect, 0.0);

        assert!(!lit(&frame, 10, 10), "the middle of a polygon is empty");
        let edge = (0..COLUMNS).filter(|column| lit(&frame, *column, 10)).count();
        assert!(edge >= 2, "the middle row should cross two sides, got {edge}");
    }

    #[test]
    fn softness_fades_the_line_out_instead_of_cutting_it() {
        let mut hard = shape(ShapeKind::Star, 4);
        let hard_frame = render(&mut hard, 0.0);

        let mut soft = shape(ShapeKind::Star, 4);
        soft.softness = 0.25;
        let soft_frame = render(&mut soft, 0.0);

        let just_off_the_arm = index(13, 12);
        assert_eq!(hard_frame.get(just_off_the_arm).unwrap().r, 0);
        let faded = soft_frame.get(just_off_the_arm).unwrap().r;
        assert!(faded > 0 && faded < 255, "expected a partial value off the arm, got {faded}");
    }

    #[test]
    fn aspect_squashes_the_figure_along_the_rig() {
        let mut wide = shape(ShapeKind::Ring, 0);
        wide.size = 0.2;
        wide.aspect = 0.8;
        let frame = render(&mut wide, 0.0);

        let horizontal = (0..COLUMNS).filter(|column| lit(&frame, *column, 10)).count();
        let vertical = (0..ROWS).filter(|row| lit(&frame, 10, *row)).count();
        assert!(horizontal > 0 && vertical > 0);

        let far_right = (10..COLUMNS).filter(|column| lit(&frame, *column, 10)).map(|c| c as i32).max().unwrap();
        let far_up = (10..ROWS).filter(|row| lit(&frame, 10, *row)).map(|r| r as i32).max().unwrap();
        assert!(far_right - 10 > far_up - 10, "a low aspect should stretch the ring across the rig");
    }

    #[test]
    fn the_background_shows_everywhere_the_figure_is_not() {
        let mut effect = shape(ShapeKind::Star, 4);
        effect.background = Pixel::new(0, 0, 40, 0);
        let frame = render(&mut effect, 0.0);
        assert_eq!(*frame.get(index(0, 0)).unwrap(), Pixel::new(0, 0, 40, 0));
    }

    #[test]
    fn a_line_is_a_single_stroke_through_its_center() {
        let mut effect = shape(ShapeKind::Line, 0);
        effect.size = 0.2;
        let frame = render(&mut effect, 0.0);

        assert!(lit(&frame, 10, 10), "the center of the stroke");
        assert!(lit(&frame, 13, 10), "and along it to the right");
        assert!(lit(&frame, 7, 10), "and to the left — a line runs both ways");
        assert!(!lit(&frame, 10, 13), "but not across it");
    }

    #[test]
    fn a_line_stops_at_its_length() {
        let mut effect = shape(ShapeKind::Line, 0);
        effect.size = 0.1;
        let frame = render(&mut effect, 0.0);

        let reach = (10..COLUMNS).filter(|column| lit(&frame, *column, 10)).map(|c| c as i32).max().unwrap();
        assert!(reach < 15, "a short line should not reach the edge of the rig, got {reach}");
    }

    #[test]
    fn a_line_can_be_placed_anywhere_and_turned() {
        let mut effect = shape(ShapeKind::Line, 0);
        effect.size = 0.15;
        effect.center_x = 0.25;
        effect.center_y = 0.75;
        // A quarter turn stands it upright.
        effect.rotation = 0.25;
        let frame = render(&mut effect, 0.0);

        let at = (5, 15);
        assert!(lit(&frame, at.0, at.1), "the stroke should sit where it was placed");
        assert!(lit(&frame, at.0, at.1 + 3), "standing upright, it reaches above its center");
        assert!(!lit(&frame, at.0 + 3, at.1), "and no longer out to the side");
        assert!(!lit(&frame, 10, 10), "the middle of the rig is left alone");
    }

    #[test]
    fn a_turning_line_sweeps_like_a_hand() {
        let mut effect = shape(ShapeKind::Line, 0);
        effect.size = 0.2;
        effect.speed = 0.25;

        let flat = render(&mut effect, 0.0);
        let upright = render(&mut effect, 1.0);
        assert!(lit(&flat, 13, 10) && !lit(&flat, 10, 13), "it starts across");
        assert!(lit(&upright, 10, 13) && !lit(&upright, 13, 10), "a quarter turn later it stands up");
    }

    /// The brightest pixel, as (column, row) — where the figure is.
    fn brightest(frame: &Frame) -> (usize, usize) {
        let mut best = (0usize, 0u8);
        for i in 0..COLUMNS * ROWS {
            let value = frame.get(i).unwrap().r;
            if value > best.1 {
                best = (i, value);
            }
        }
        (best.0 / ROWS, best.0 % ROWS)
    }

    fn lit_pixels(frame: &Frame) -> usize {
        (0..COLUMNS * ROWS).filter(|i| frame.get(*i).unwrap().r > 0).count()
    }

    #[test]
    fn a_figure_travels_across_the_rig() {
        let mut effect = shape(ShapeKind::Ring, 2);
        effect.size = 0.15;
        effect.center_x = 0.2;
        effect.drift_x = 0.1;

        let (start, _) = brightest(&render(&mut effect, 0.0));
        let (later, _) = brightest(&render(&mut effect, 3.0));
        assert!(later > start, "the figure should have moved along the rig: {start} then {later}");
    }

    #[test]
    fn a_figure_travels_up_the_bars() {
        let mut effect = shape(ShapeKind::Ring, 2);
        effect.size = 0.15;
        effect.center_y = 0.2;
        effect.drift_y = 0.1;

        let (_, start) = brightest(&render(&mut effect, 0.0));
        let (_, later) = brightest(&render(&mut effect, 3.0));
        assert!(later > start, "the figure should have climbed: {start} then {later}");
    }

    #[test]
    fn without_wrapping_a_figure_leaves_and_stays_gone() {
        let mut effect = shape(ShapeKind::Ring, 2);
        effect.size = 0.15;
        effect.drift_x = 0.5;
        assert_eq!(lit_pixels(&render(&mut effect, 10.0)), 0, "it should be long gone");
    }

    #[test]
    fn wrapping_brings_it_back_in_the_other_side() {
        let mut effect = shape(ShapeKind::Ring, 2);
        effect.size = 0.15;
        effect.drift_x = 0.5;
        effect.wrap = true;
        assert!(lit_pixels(&render(&mut effect, 10.0)) > 0, "a wrapping figure should still be on the rig");
    }

    #[test]
    fn a_wrapping_figure_crossing_the_edge_is_drawn_on_both_sides() {
        // The point of measuring the short way round: at the seam the figure
        // is half off one end and half onto the other, not missing.
        let mut effect = shape(ShapeKind::Ring, 2);
        effect.size = 0.15;
        effect.thickness = 0.1;
        effect.center_x = 0.0;
        effect.wrap = true;
        let frame = render(&mut effect, 0.0);

        let left_end = (0..ROWS).any(|row| frame.get(row).unwrap().r > 0);
        let right_end = (0..ROWS).any(|row| frame.get((COLUMNS - 1) * ROWS + row).unwrap().r > 0);
        assert!(left_end && right_end, "the figure should straddle the seam: {left_end} / {right_end}");
    }

    #[test]
    fn a_still_figure_is_unchanged_by_the_travel_controls() {
        let mut effect = shape(ShapeKind::Star, 6);
        let early = render(&mut effect, 0.0);
        let later = render(&mut effect, 8.0);
        assert_eq!(early, later, "no speed and no drift means nothing moves");
    }
}
