use lighting_core::Frame;
use lighting_effects::{Effect, RenderContext};
use serde_json::Value;

/// A moving effect held to the music.
///
/// Every moving effect runs on a clock times a rate: its speed, rate or
/// frequency. Held to the tempo, its clock is the beat count instead, scaled
/// so each of its moves — a sweep from one end to the other, a pass, a flash,
/// a burst — takes `beats` beats and starts on a beat. The rate it was set to
/// no longer matters: the music sets it.
pub struct TempoSynced {
    inner: Box<dyn Effect + Send>,
    /// Beats each move takes.
    beats: f64,
    /// The effect's own rate, in cycles per second of its clock.
    rate: f64,
    /// Moves in one cycle of the effect: a bounce's cycle is a round trip,
    /// two sweeps.
    moves: f64,
}

/// How many moves one cycle of an effect holds.
fn moves_per_cycle(effect: &str) -> f64 {
    match effect {
        "bounce" => 2.0,
        _ => 1.0,
    }
}

impl TempoSynced {
    /// Holds `inner` to the tempo, or leaves it as it is when it does not move.
    pub fn wrap(inner: Box<dyn Effect + Send>, beats: f64, effect: &str) -> Box<dyn Effect + Send> {
        let params = inner.parameters();
        let rate = ["speed", "rate", "frequency"]
            .iter()
            .find_map(|key| params.get(*key).and_then(Value::as_f64))
            .unwrap_or(0.0)
            .abs();
        if rate < 1e-6 || !beats.is_finite() {
            return inner;
        }
        Box::new(Self { inner, beats, rate, moves: moves_per_cycle(effect) })
    }

    fn clock(&self, ctx: &RenderContext) -> RenderContext {
        RenderContext { time_seconds: ctx.beat / (self.beats * self.moves * self.rate), ..*ctx }
    }
}

impl Effect for TempoSynced {
    fn prepare(&mut self, ctx: &RenderContext) {
        let ctx = self.clock(ctx);
        self.inner.prepare(&ctx);
    }

    fn render(&mut self, ctx: &RenderContext, frame: &mut Frame) {
        let ctx = self.clock(ctx);
        self.inner.render(&ctx, frame);
    }

    fn render_lit(&mut self, ctx: &RenderContext, light: &Frame, frame: &mut Frame) {
        let ctx = self.clock(ctx);
        self.inner.render_lit(&ctx, light, frame);
    }

    fn reset(&mut self) {
        self.inner.reset();
    }

    fn parameters(&self) -> Value {
        self.inner.parameters()
    }
}

#[cfg(test)]
mod tests {
    use crate::effect_spec::{build_effect, EffectSpec};
    use lighting_core::{Frame, Rig};
    use lighting_effects::RenderContext;
    use serde_json::json;

    /// Where the bounce's head is: the brightest pixel.
    fn head_at(spec: &EffectSpec, beat: f64) -> usize {
        let grid = Rig::uniform(1, 21).logical_grid();
        let mut effect = build_effect(spec, &grid);
        let mut frame = Frame::black(21);
        // The clock in seconds says something else entirely: only the beat counts.
        let ctx = RenderContext { total_pixels: 21, time_seconds: 123.4, frame_index: 0, seed: 0, beat };
        effect.render(&ctx, &mut frame);
        (0..21).max_by_key(|&i| frame.get(i).map(|p| p.r as u32 + p.g as u32 + p.b as u32).unwrap_or(0)).unwrap()
    }

    #[test]
    fn a_synced_bounce_reaches_one_end_then_the_other_on_each_beat() {
        let spec = EffectSpec::new("bounce", json!({ "sync": 1, "speed": 0.37, "width": 0.02, "tail": 0.05 }));
        assert_eq!(head_at(&spec, 4.0), 0);
        assert_eq!(head_at(&spec, 5.0), 20);
        assert_eq!(head_at(&spec, 6.0), 0);
        assert_eq!(head_at(&spec, 5.5), 10);
    }

    #[test]
    fn two_beats_per_side_takes_twice_as_long() {
        let spec = EffectSpec::new("bounce", json!({ "sync": 2, "width": 0.02, "tail": 0.05 }));
        assert_eq!(head_at(&spec, 2.0), 20);
        assert_eq!(head_at(&spec, 1.0), 10);
    }

    #[test]
    fn without_sync_the_clock_in_seconds_still_runs_it() {
        let grid = Rig::uniform(1, 21).logical_grid();
        let spec = EffectSpec::new("bounce", json!({ "speed": 0.5, "width": 0.02, "tail": 0.05 }));
        let mut effect = build_effect(&spec, &grid);
        let mut frame = Frame::black(21);
        effect.render(&RenderContext { total_pixels: 21, time_seconds: 1.0, frame_index: 0, seed: 0, beat: 0.0 }, &mut frame);
        assert!(frame.get(20).unwrap().r > 0);
    }

    #[test]
    fn a_synced_strobe_flashes_on_the_beat() {
        let grid = Rig::uniform(1, 4).logical_grid();
        let spec = EffectSpec::new("strobe", json!({ "sync": 1, "frequency": 9.0, "duty_cycle": 0.2 }));
        let lit = |beat: f64| {
            let mut effect = build_effect(&spec, &grid);
            let mut frame = Frame::black(4);
            effect.render(&RenderContext { total_pixels: 4, time_seconds: 0.0, frame_index: 0, seed: 0, beat }, &mut frame);
            let p = *frame.get(0).unwrap();
            p.r as u32 + p.g as u32 + p.b as u32 + p.w as u32 > 0
        };
        assert!(lit(3.05));
        assert!(!lit(3.6));
    }
}
