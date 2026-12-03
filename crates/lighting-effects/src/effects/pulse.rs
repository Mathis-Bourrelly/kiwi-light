use lighting_core::{Frame, Pixel};
use serde_json::json;

use crate::color::{fill, lerp_pixel};
use crate::context::RenderContext;
use crate::effect::Effect;
use crate::shape::Waveform;

/// A whole-rig brightness envelope cycling between two colors.
///
/// This subsumes what used to be a separate `breath` effect: that differed
/// from `pulse` only in its curve, which is a parameter (`waveform`), not a
/// distinct effect. `breath` still loads — it builds this with
/// `waveform: "breath"` — so existing shows keep working.
pub struct Pulse {
    pub color: Pixel,
    /// Color shown at the bottom of the cycle. Black gives the classic pulse
    /// to darkness; a dim tint keeps the rig visible between beats.
    pub background: Pixel,
    /// Cycles per second.
    pub speed: f32,
    pub waveform: Waveform,
    /// Floor of the cycle, in [0.0, 1.0] — how far toward `background` the dip
    /// goes. Raise it to keep a pulse from ever going fully dark.
    pub floor: f32,
    /// Ceiling of the cycle: the brightness reached at the top.
    pub intensity: f32,
}

impl Effect for Pulse {
    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let floor = self.floor.clamp(0.0, 1.0);
        let ceiling = self.intensity.clamp(0.0, 1.0).max(floor);
        let level = self.waveform.sample(ctx.time_seconds as f32 * self.speed);
        fill(frame, lerp_pixel(self.background, self.color, floor + level * (ceiling - floor)));
    }

    fn parameters(&self) -> serde_json::Value {
        json!({
            "type": "pulse",
            "color": self.color,
            "background": self.background,
            "speed": self.speed,
            "waveform": self.waveform,
            "floor": self.floor,
            "intensity": self.intensity,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx_at(time_seconds: f64) -> RenderContext {
        RenderContext { total_pixels: 4, time_seconds, frame_index: 0, seed: 0, beat: 0.0 }
    }

    fn pulse(waveform: Waveform) -> Pulse {
        Pulse {
            color: Pixel::new(200, 0, 0, 0),
            background: Pixel::BLACK,
            speed: 1.0,
            waveform,
            floor: 0.0,
            intensity: 1.0,
        }
    }

    #[test]
    fn a_sine_pulse_peaks_a_quarter_of_the_way_through_its_cycle() {
        let mut effect = pulse(Waveform::Sine);
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.25), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 200);
    }

    #[test]
    fn the_floor_keeps_a_pulse_off_black() {
        let mut effect = pulse(Waveform::Sine);
        effect.floor = 0.4;
        let mut frame = Frame::black(4);
        // Three quarters through a sine cycle is the trough.
        effect.render(&ctx_at(0.75), &mut frame);
        assert_eq!(frame.get(0).unwrap().r, 80, "trough should sit at 40% of the color, not at black");
    }

    #[test]
    fn breath_and_sine_are_genuinely_different_curves() {
        // The whole reason `breath` folds in here rather than being deleted.
        let mut frames = Vec::new();
        for waveform in [Waveform::Sine, Waveform::Breath] {
            let mut effect = pulse(waveform);
            let mut frame = Frame::black(4);
            effect.render(&ctx_at(0.4), &mut frame);
            frames.push(frame.get(0).unwrap().r);
        }
        assert_ne!(frames[0], frames[1]);
    }

    #[test]
    fn the_background_color_shows_at_the_bottom_of_the_cycle() {
        let mut effect = pulse(Waveform::Sine);
        effect.background = Pixel::new(0, 0, 60, 0);
        let mut frame = Frame::black(4);
        effect.render(&ctx_at(0.75), &mut frame);
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 0, 60, 0));
    }
}
