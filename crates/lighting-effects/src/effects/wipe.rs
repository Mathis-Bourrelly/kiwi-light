use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::axis::Track;
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// An edge that sweeps across the rig, revealing the color behind it, then
/// loops (docs section 14, 23).
pub struct Wipe {
    /// Whether the edge sweeps across the rig or up every bar at once — the
    /// latter fills the bars from the floor like water rising.
    pub track: Track,
    pub color: Pixel,
    pub background: Pixel,
    pub speed: f32,
    /// How wide the transition is, in [0.0, 1.0] of the rig. 0 is the hard
    /// edge this always had; larger values give a gradient wipe.
    pub softness: f32,
    /// Sweeps out and back rather than snapping to the start each loop, so a
    /// slow wipe stops flicking back at the end of every cycle.
    pub ping_pong: bool,
    pub direction: Direction,
    pub intensity: f32,
}

impl Effect for Wipe {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let cycle = (ctx.time_seconds as f32 * self.speed).rem_euclid(1.0);
        let threshold = if self.ping_pong { 1.0 - (2.0 * cycle - 1.0).abs() } else { cycle };
        let softness = self.softness.max(0.0);

        for i in 0..frame.len() {
            let along = self.track.position(ctx, i);
            let position = match self.direction {
                Direction::LeftToRight => along,
                Direction::RightToLeft => 1.0 - along,
            };

            let revealed = if softness <= 0.0 {
                if position <= threshold {
                    1.0
                } else {
                    0.0
                }
            } else {
                ((threshold - position) / softness + 0.5).clamp(0.0, 1.0)
            };

            let color = lerp_pixel(self.background, self.color, revealed);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "wipe",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "softness": self.softness,
            "ping_pong": self.ping_pong,
            "direction": self.direction,
            "axis": self.track.axis,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::Axis;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 11, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn wipe() -> Wipe {
        Wipe {
            track: Track::rig(),
            color: Pixel::new(255, 255, 255, 255),
            background: Pixel::BLACK,
            speed: 0.5,
            softness: 0.0,
            ping_pong: false,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        }
    }

    #[test]
    fn the_edge_sweeps_across_the_rig() {
        let mut effect = wipe();
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 255, "behind the edge");
        assert_eq!(frame.get(10).unwrap().r, 0, "ahead of the edge");
        assert_eq!(frame.get(5).unwrap().r, 255, "the edge is at the midpoint");
    }

    #[test]
    fn direction_flips_which_end_it_starts_from() {
        let mut effect = wipe();
        effect.direction = Direction::RightToLeft;
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(frame.get(10).unwrap().r, 255);
        assert_eq!(frame.get(0).unwrap().r, 0);
    }

    #[test]
    fn softness_turns_the_edge_into_a_gradient() {
        let mut effect = wipe();
        effect.softness = 0.4;
        let mut frame = Frame::black(11);
        effect.render(&ctx_at(1.0), &mut frame);
        let value = frame.get(6).unwrap().r;
        assert!(value > 0 && value < 255, "expected a partial reveal just past the edge, got {value}");
    }

    #[test]
    fn ping_pong_returns_the_edge_instead_of_snapping_back() {
        let mut effect = wipe();
        effect.ping_pong = true;
        let mut frame = Frame::black(11);
        // Three quarters through the cycle the edge is halfway back.
        effect.render(&ctx_at(1.5), &mut frame);
        assert_eq!(frame.get(5).unwrap().r, 255);
        assert_eq!(frame.get(6).unwrap().r, 0);
    }

    /// Four bars of five pixels each — a stand-in for a real pixel-bar rig.
    fn bars() -> Vec<lighting_core::GridCell> {
        (0..4)
            .flat_map(|column| (0..5).map(move |row| lighting_core::GridCell { column, columns: 4, row, rows: 5 }))
            .collect()
    }

    #[test]
    fn up_the_bars_the_edge_fills_every_column_from_its_foot() {
        let mut effect = wipe();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 1.0;
        effect.softness = 0.0;
        let mut frame = Frame::black(20);
        // A quarter into the cycle: the bottom of each bar is lit, the top is not.
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.25, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        for column in 0..4 {
            assert!(frame.get(column * 5).unwrap().r > 0, "column {column} should be lit at its foot");
            assert_eq!(*frame.get(column * 5 + 4).unwrap(), Pixel::BLACK, "column {column} should still be dark at its tip");
        }
    }
}
