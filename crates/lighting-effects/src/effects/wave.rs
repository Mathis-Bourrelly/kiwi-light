use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{lerp_pixel, scale_pixel};
use crate::axis::Track;
use crate::context::RenderContext;
use crate::direction::Direction;
use crate::effect::Effect;

/// Travelling bands of color with a soft falloff on both sides (docs section 13).
///
/// Unlike `bounce`, this wraps: a band leaving one end reappears at the other.
pub struct Wave {
    /// Whether the bands travel along the rig or up every bar at once.
    pub track: Track,
    pub color: Pixel,
    /// What shows between the bands.
    pub background: Pixel,
    /// Cycles across the full rig per second.
    pub speed: f32,
    /// Width of the fully-lit band, in [0.0, 1.0] of the rig length.
    pub width: f32,
    /// Extra falloff distance beyond `width`, in [0.0, 1.0] of the rig length.
    pub tail: f32,
    /// How many evenly spaced bands travel at once.
    pub count: usize,
    pub direction: Direction,
    /// How far apart the columns are pushed when running up the bars, in
    /// [0.0, 1.0] of a cycle. This is what makes a band read as a wave across
    /// the rig rather than every bar pulsing in unison.
    pub stagger: f32,
    pub intensity: f32,
}

impl Effect for Wave {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let count = self.count.max(1);
        let spacing = 1.0 / count as f32;
        let center = (ctx.time_seconds as f32 * self.speed * self.direction.sign()).rem_euclid(1.0);
        let half_width = self.width / 2.0;

        for i in 0..frame.len() {
            // Distance to the nearest band, wrapped within one band's spacing.
            let center = (center + self.track.stagger(i, self.stagger)).rem_euclid(1.0);
            let raw = (self.track.position(ctx, i) - center).rem_euclid(spacing);
            let distance = raw.min(spacing - raw);

            let brightness = if distance <= half_width {
                1.0
            } else if self.tail > 0.0 {
                (1.0 - (distance - half_width) / self.tail).max(0.0)
            } else {
                0.0
            };

            let color = lerp_pixel(self.background, self.color, brightness);
            let _ = frame.set(i, scale_pixel(color, self.intensity));
        }
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "wave",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "width": self.width,
            "tail": self.tail,
            "count": self.count,
            "direction": self.direction,
            "axis": self.track.axis,
            "stagger": self.stagger,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::Axis;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 21, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn wave() -> Wave {
        Wave {
            track: Track::rig(),
            stagger: 0.0,
            color: Pixel::new(0, 80, 255, 20),
            background: Pixel::BLACK,
            speed: 0.5,
            // Narrow enough that exactly one pixel sits inside the lit core,
            // so the brightest pixel is unambiguous.
            width: 0.02,
            tail: 0.1,
            count: 1,
            direction: Direction::LeftToRight,
            intensity: 1.0,
        }
    }

    /// The *first* brightest pixel. The band wraps, so position 1.0 is the
    /// same place as position 0.0 and both ends tie whenever the band sits at
    /// the start — `max_by_key` would report the far end.
    fn brightest_index(frame: &Frame) -> usize {
        let peak = (0..frame.len()).map(|i| frame.get(i).unwrap().b).max().unwrap();
        (0..frame.len()).find(|i| frame.get(*i).unwrap().b == peak).unwrap()
    }

    #[test]
    fn the_band_starts_at_the_beginning_of_the_rig() {
        let mut effect = wave();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(brightest_index(&frame), 0);
    }

    #[test]
    fn the_band_travels_along_the_rig() {
        let mut effect = wave();
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(1.0), &mut frame);
        assert_eq!(brightest_index(&frame), 10, "half a cycle in half the rig");
    }

    #[test]
    fn count_puts_several_bands_on_the_rig_at_once() {
        let mut effect = wave();
        effect.count = 3;
        // Wide enough to catch a pixel even where a band falls between two.
        effect.width = 0.06;
        effect.tail = 0.0;
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);

        let lit: Vec<usize> = (0..21).filter(|i| frame.get(*i).unwrap().b > 0).collect();
        assert!(lit.len() >= 3, "expected at least one lit pixel per band, got {lit:?}");
        assert!(lit.iter().any(|i| (6..=8).contains(i)), "no band near the first third: {lit:?}");
        assert!(lit.iter().any(|i| (13..=15).contains(i)), "no band near the second third: {lit:?}");
    }

    #[test]
    fn intensity_dims_the_whole_band() {
        let mut effect = wave();
        effect.intensity = 0.5;
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(frame.get(0).unwrap().b, 128);
    }

    #[test]
    fn the_background_fills_the_gaps() {
        let mut effect = wave();
        effect.background = Pixel::new(20, 0, 0, 0);
        let mut frame = Frame::black(21);
        effect.render(&ctx_at(0.0), &mut frame);
        assert_eq!(*frame.get(10).unwrap(), Pixel::new(20, 0, 0, 0));
    }

    /// Four bars of five pixels each — a stand-in for a real pixel-bar rig.
    fn bars() -> Vec<lighting_core::GridCell> {
        (0..4)
            .flat_map(|column| (0..5).map(move |row| lighting_core::GridCell { column, columns: 4, row, rows: 5 }))
            .collect()
    }

    #[test]
    fn up_the_bars_the_band_travels_inside_every_column() {
        let mut effect = wave();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        effect.width = 0.1;
        effect.tail = 0.1;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        for column in 0..4 {
            let foot = *frame.get(column * 5).unwrap();
            assert!(foot.b > 200, "column {column} should be lit at its foot, got {foot:?}");
        }
    }

    #[test]
    fn stagger_turns_bars_pulsing_in_unison_into_a_wave() {
        let mut effect = wave();
        effect.track = Track::new(bars(), Axis::Bar);
        effect.speed = 0.0;
        effect.width = 0.1;
        effect.tail = 0.1;
        effect.stagger = 1.0;
        let mut frame = Frame::black(20);
        effect.render(&RenderContext { total_pixels: 20, time_seconds: 0.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);

        let peaks: Vec<usize> = (0..4)
            .map(|column| (0..5).max_by_key(|row| frame.get(column * 5 + row).unwrap().b).unwrap())
            .collect();
        assert!(peaks.windows(2).any(|pair| pair[0] != pair[1]), "bands should sit at different heights: {peaks:?}");
    }
}
