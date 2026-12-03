use lighting_core::{Frame, GridCell, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::field;

/// A bar of light crossing the rig, at any angle.
///
/// `wipe` is an edge and `chase` is a block that runs along the wire; both
/// only know one direction. This is the 2D one: a band with two soft sides,
/// travelling square to whatever angle it is set to, so it can cross the rig
/// diagonally, fall through it from above, or stand still and simply be a bar
/// of light somewhere.
///
/// It is also the mask to reach for. Multiplied under a texture, the texture
/// is only visible where the beam is, which is how a shaft of light picks a
/// slice out of something that knows nothing about beams.
pub struct Beam {
    pub grid: Vec<GridCell>,
    pub color: Pixel,
    pub background: Pixel,
    /// Which way the beam travels, in degrees: 0 crosses the rig left to
    /// right, 90 falls down the bars.
    pub angle_degrees: f32,
    /// How thick the beam is, as a fraction of the crossing it makes.
    pub width: f32,
    /// How far it fades out past its edge. 0 is a hard-edged bar.
    pub softness: f32,
    /// How many beams are spaced evenly across the crossing.
    pub count: usize,
    /// Crossings per second. Negative goes the other way; 0 parks it.
    pub speed: f32,
    /// Where a parked beam sits, in [0.0, 1.0] of the crossing.
    pub offset: f32,
    /// Sweeps out and back instead of snapping to the start each time round.
    pub ping_pong: bool,
    pub intensity: f32,
}

impl Beam {
    /// How lit a point is, from its position along the crossing.
    fn brightness(&self, position: f32, head: f32) -> f32 {
        let count = self.count.max(1) as f32;
        let half_width = (self.width.max(0.0) / 2.0).max(1e-4);
        let softness = self.softness.max(0.0);

        // Distance to the nearest beam, measured on a line that wraps: with
        // several beams the rig is divided into that many equal stretches, and
        // a beam lives at the same place in each one.
        let phase = ((position - head) * count).rem_euclid(1.0);
        let distance = phase.min(1.0 - phase) / count;

        if distance <= half_width {
            1.0
        } else if softness > 0.0 {
            (1.0 - (distance - half_width) / softness).max(0.0)
        } else {
            0.0
        }
    }
}

impl Effect for Beam {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let turn = self.angle_degrees.to_radians();

        // The crossing is as wide as the rig is at this angle, so a diagonal
        // beam travels the whole way rather than stopping short.
        let mut reach: f32 = 1e-4;
        for (x, y) in field::corners(&self.grid) {
            let (rx, _) = field::rotate(x, y, 0.5, 0.5, turn);
            reach = reach.max(rx.abs() * 2.0);
        }

        let travel = ctx.time_seconds as f32 * self.speed + self.offset;
        let head = if self.ping_pong { 1.0 - (2.0 * travel.rem_euclid(1.0) - 1.0).abs() } else { travel };

        for i in 0..frame.len() {
            let (x, y) = field::point(&self.grid, ctx, i);
            let (rx, _) = field::rotate(x, y, 0.5, 0.5, turn);
            let position = 0.5 + rx / reach;

            let lit = self.brightness(position, head);
            let _ = frame.set(i, scale_pixel(lerp_pixel(self.background, self.color, lit), self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "beam",
            "color": self.color,
            "background": self.background,
            "angle": self.angle_degrees,
            "width": self.width,
            "softness": self.softness,
            "count": self.count,
            "speed": self.speed,
            "offset": self.offset,
            "ping_pong": self.ping_pong,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 11;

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

    fn beam() -> Beam {
        Beam {
            grid: grid(),
            color: Pixel::new(255, 255, 255, 0),
            background: Pixel::BLACK,
            angle_degrees: 0.0,
            width: 0.12,
            softness: 0.0,
            count: 1,
            speed: 0.0,
            offset: 0.5,
            ping_pong: false,
            intensity: 1.0,
        }
    }

    fn render(effect: &mut Beam, time: f64) -> Frame {
        let mut frame = Frame::black(SIZE * SIZE);
        effect.render(&ctx_at(time), &mut frame);
        frame
    }

    #[test]
    fn a_parked_beam_stands_where_it_is_put() {
        let mut effect = beam();
        let frame = render(&mut effect, 0.0);

        // Middle column lit, edges dark, and the whole column lit the same:
        // a vertical bar standing across the rig.
        for row in 0..SIZE {
            assert_eq!(*frame.get(at(5, row)).unwrap(), effect.color, "row {row} of the middle bar");
            assert_eq!(*frame.get(at(0, row)).unwrap(), Pixel::BLACK, "row {row} of the first bar");
        }
    }

    #[test]
    fn a_quarter_turn_lays_the_beam_flat() {
        let mut effect = beam();
        effect.angle_degrees = 90.0;
        let frame = render(&mut effect, 0.0);

        // Now it is a horizontal bar: the middle row of every bar is lit.
        for column in 0..SIZE {
            assert_eq!(*frame.get(at(column, 5)).unwrap(), effect.color, "bar {column}");
            assert_eq!(*frame.get(at(column, 0)).unwrap(), Pixel::BLACK, "floor of bar {column}");
        }
    }

    #[test]
    fn it_travels_with_time() {
        let mut effect = beam();
        effect.speed = 0.25;
        effect.offset = 0.0;
        assert_ne!(render(&mut effect, 0.0), render(&mut effect, 1.0));
    }

    #[test]
    fn several_beams_are_spaced_evenly() {
        let mut effect = beam();
        effect.count = 2;
        effect.offset = 0.0;
        effect.width = 0.06;
        let frame = render(&mut effect, 0.0);

        let lit: Vec<usize> = (0..SIZE).filter(|column| *frame.get(at(*column, 5)).unwrap() != Pixel::BLACK).collect();
        assert_eq!(lit, vec![0, 5, 10], "two beams on a wrapping line light both ends and the middle: {lit:?}");
    }

    #[test]
    fn softness_fades_the_edges_instead_of_cutting_them() {
        let mut hard = beam();
        let mut soft = beam();
        soft.softness = 0.25;

        let hard_frame = render(&mut hard, 0.0);
        let soft_frame = render(&mut soft, 0.0);

        let just_outside = at(3, 5);
        assert_eq!(*hard_frame.get(just_outside).unwrap(), Pixel::BLACK);
        assert!(soft_frame.get(just_outside).unwrap().r > 0, "a soft beam should still reach there");
    }

    #[test]
    fn without_a_layout_it_still_crosses_the_rig() {
        let mut effect = beam();
        effect.grid = Vec::new();
        let frame = render(&mut effect, 0.0);
        assert!((0..SIZE * SIZE).any(|i| *frame.get(i).unwrap() != Pixel::BLACK), "the beam vanished");
    }
}
