use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::scale_pixel;
use crate::context::RenderContext;
use crate::effect::Effect;

/// Makes another look hit on the beat: full on each beat, then falling away
/// until the next one. Short decay is a strobe on the tempo; long decay is a
/// look that breathes with the music.
///
/// It reads the shared beat count rather than its own clock, so every look
/// following the tempo hits on the same beat, however long ago it started.
pub struct Beat {
    pub look: Box<dyn Effect + Send>,
    /// How many beats between two hits: 1 is every beat, 0.5 twice a beat, 4
    /// once a bar.
    pub every: f64,
    /// How much of the gap the hit takes to fall away, in [0.0, 1.0].
    pub decay: f32,
    /// The level it falls to between hits, in [0.0, 1.0]: 0 goes dark, 0.3
    /// keeps the look glowing under the hits.
    pub floor: f32,
}

impl Beat {
    /// The level at this instant, in [0.0, 1.0].
    fn level(&self, beat: f64) -> f32 {
        let every = if self.every > 0.0 { self.every } else { 1.0 };
        let phase = (beat / every).rem_euclid(1.0) as f32;
        let decay = self.decay.clamp(0.01, 1.0);
        let hit = (1.0 - phase / decay).max(0.0);
        let floor = self.floor.clamp(0.0, 1.0);
        floor + (1.0 - floor) * hit * hit
    }
}

impl Effect for Beat {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        self.look.render(ctx, frame);
        let level = self.level(ctx.beat);
        for i in 0..frame.len() {
            let pixel = *frame.get(i).unwrap_or(&Pixel::BLACK);
            let _ = frame.set(i, scale_pixel(pixel, level));
        }
    }

    fn reset(&mut self) {
        self.look.reset();
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "beat",
            "every": self.every,
            "decay": self.decay,
            "floor": self.floor,
            "look": self.look.parameters(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effects::Solid;

    fn beat(every: f64, decay: f32, floor: f32) -> Beat {
        Beat { look: Box::new(Solid { color: Pixel::new(200, 0, 0, 0), intensity: 1.0 }), every, decay, floor }
    }

    fn red_at(effect: &mut Beat, beat: f64) -> u8 {
        let ctx = RenderContext { total_pixels: 2, time_seconds: 0.0, frame_index: 0, seed: 0, beat };
        let mut frame = Frame::black(2);
        effect.render(&ctx, &mut frame);
        frame.get(0).unwrap().r
    }

    #[test]
    fn it_is_full_on_the_beat_and_dark_after_the_decay() {
        let mut effect = beat(1.0, 0.5, 0.0);
        assert_eq!(red_at(&mut effect, 3.0), 200);
        assert_eq!(red_at(&mut effect, 3.6), 0);
        assert!(red_at(&mut effect, 3.2) < 200);
    }

    #[test]
    fn every_two_beats_skips_the_odd_ones() {
        let mut effect = beat(2.0, 0.25, 0.0);
        assert_eq!(red_at(&mut effect, 4.0), 200);
        assert_eq!(red_at(&mut effect, 5.0), 0);
    }

    #[test]
    fn the_floor_keeps_it_glowing_between_hits() {
        let mut effect = beat(1.0, 0.2, 0.5);
        assert_eq!(red_at(&mut effect, 0.9), 100);
    }
}
