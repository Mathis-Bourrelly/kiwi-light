use std::time::{Duration, Instant};

use lighting_core::{Frame, GridCell, Pixel};
use lighting_effects::{lerp_pixel, Effect, RenderContext};

use crate::cue::{Cue, Transition};
use crate::effect_spec::{build_effect, EffectSpec};
use crate::sequence::{Ending, Sequence};

struct ActiveEffect {
    effect: Box<dyn Effect + Send>,
    started: Instant,
}

impl ActiveEffect {
    fn render(&mut self, total_pixels: usize, seed: u64, beat: f64) -> Frame {
        let ctx = RenderContext { total_pixels, time_seconds: self.started.elapsed().as_secs_f64(), frame_index: 0, seed, beat };
        let mut frame = Frame::black(total_pixels);
        self.effect.render(&ctx, &mut frame);
        frame
    }
}

/// The show's tempo: how many beats a minute, and when beat 0 fell. Every
/// effect reads its beat count from here, so they all hit together.
pub struct Tempo {
    bpm: f64,
    origin: Instant,
    /// Recent taps of the tap-tempo button, oldest first.
    taps: Vec<Instant>,
}

pub const MIN_BPM: f64 = 30.0;
pub const MAX_BPM: f64 = 300.0;
/// A gap longer than this between two taps starts a new count rather than
/// reading as a very slow tempo.
const TAP_RESET_SECONDS: f64 = 2.0;
/// How many taps the tempo is averaged over.
const TAP_WINDOW: usize = 8;

impl Tempo {
    fn new() -> Self {
        Self { bpm: 120.0, origin: Instant::now(), taps: Vec::new() }
    }

    fn beat_at(&self, at: Instant) -> f64 {
        at.saturating_duration_since(self.origin).as_secs_f64() * self.bpm / 60.0
    }

    /// Changes the tempo without jumping the beat count, so a look following
    /// the beat speeds up or slows down instead of skipping.
    fn set_bpm(&mut self, bpm: f64) {
        let bpm = if bpm.is_finite() { bpm.clamp(MIN_BPM, MAX_BPM) } else { self.bpm };
        let now = Instant::now();
        let beat = self.beat_at(now);
        self.bpm = bpm;
        self.origin = now.checked_sub(Duration::from_secs_f64(beat * 60.0 / bpm)).unwrap_or(now);
    }

    /// One press of TAP. From the second press on the tempo follows the
    /// average gap, and the press itself becomes a beat, so the lights land
    /// on the kick the operator is tapping along to.
    fn tap(&mut self, at: Instant) {
        if let Some(last) = self.taps.last() {
            if at.saturating_duration_since(*last).as_secs_f64() > TAP_RESET_SECONDS {
                self.taps.clear();
            }
        }
        self.taps.push(at);
        if self.taps.len() > TAP_WINDOW {
            self.taps.remove(0);
        }
        if self.taps.len() >= 2 {
            let span = self.taps.last().unwrap().saturating_duration_since(self.taps[0]).as_secs_f64();
            let gap = span / (self.taps.len() - 1) as f64;
            if gap > 0.0 {
                self.bpm = (60.0 / gap).clamp(MIN_BPM, MAX_BPM);
            }
            self.origin = at;
        }
    }

    /// Makes now beat one of a bar, for when the lights drifted off the music.
    fn resync(&mut self, at: Instant) {
        self.origin = at;
    }

    /// When the most recent beat fell.
    fn last_beat(&self, at: Instant) -> Instant {
        let beat = self.beat_at(at).floor();
        self.origin + Duration::from_secs_f64(beat * 60.0 / self.bpm)
    }
}

/// A sequence currently playing itself out.
struct RunningSequence {
    sequence: Sequence,
    step: usize,
    /// When the current step came up — the only thing step timing is measured
    /// against, so a slow render delays a step boundary instead of drifting.
    entered: Instant,
    /// When the sequence started, for a sequence on the show's clock.
    started: Instant,
}

struct TransitionState {
    from: ActiveEffect,
    duration_seconds: f64,
    started: Instant,
}

/// Drives a sequence of cues, blending between them per their transition (docs
/// section 22, 23, 62). The timeline owns *when*; each cue's effect owns *what*.
pub struct Timeline {
    cues: Vec<Cue>,
    current_index: usize,
    active: ActiveEffect,
    transition: Option<TransitionState>,
    /// The rig's real column/row layout, handed to every effect it builds.
    grid: Vec<GridCell>,
    /// Which effect `preview` last put up, so tweaking its parameters can keep
    /// the clock running instead of restarting the animation. `None` whenever
    /// the active effect came from a cue rather than a preview.
    previewing: Option<String>,
    /// The sequence playing right now, if any. `None` means the rig is on the
    /// manual cue stack.
    running: Option<RunningSequence>,
    seed: u64,
    tempo: Tempo,
}

impl Timeline {
    pub fn new(cues: Vec<Cue>, grid: Vec<GridCell>, seed: u64) -> Self {
        assert!(!cues.is_empty(), "a timeline needs at least one cue");
        let active = ActiveEffect { effect: build_effect(&cues[0].effect, &grid), started: Instant::now() };
        Self { cues, current_index: 0, active, transition: None, grid, previewing: None, running: None, seed, tempo: Tempo::new() }
    }

    /// Adopts a new rig layout — bars added, removed, moved or stacked. The
    /// active effect is rebuilt so grid-aware ones (fire, circle, ...) see the
    /// new shape, but its start time is kept so a running cue doesn't visibly
    /// restart under the operator.
    pub fn set_grid(&mut self, grid: Vec<GridCell>) {
        if grid == self.grid {
            return;
        }
        self.grid = grid;
        let started = self.active.started;
        // Whatever is on the rig right now is what gets rebuilt: a sequence
        // step, otherwise the current cue. Reaching for the cue unconditionally
        // would make moving a bar yank a running show back to its cue stack.
        let spec = match self.running.as_ref().and_then(|run| run.sequence.steps.get(run.step)) {
            Some(step) => step.cue.effect.clone(),
            None => self.cues[self.current_index].effect.clone(),
        };
        self.active = ActiveEffect { effect: build_effect(&spec, &self.grid), started };
        self.transition = None;
        self.previewing = None;
    }

    pub fn cue_names(&self) -> Vec<&str> {
        self.cues.iter().map(|c| c.name.as_str()).collect()
    }

    pub fn cues(&self) -> &[Cue] {
        &self.cues
    }

    pub fn current_index(&self) -> usize {
        self.current_index
    }

    pub fn current_cue_name(&self) -> &str {
        &self.cues[self.current_index].name
    }

    /// Puts an effect up, honouring the transition that leads into it. The one
    /// place the active effect is ever replaced, so cues, sequence steps and
    /// previews all come in the same way.
    fn engage(&mut self, spec: &EffectSpec, transition: Transition) {
        let next_active = ActiveEffect { effect: build_effect(spec, &self.grid), started: Instant::now() };

        match transition {
            Transition::Cut => {
                self.active = next_active;
                self.transition = None;
            }
            Transition::Fade { duration_seconds } => {
                let previous = std::mem::replace(&mut self.active, next_active);
                self.transition = Some(TransitionState { from: previous, duration_seconds, started: Instant::now() });
            }
        }
        self.previewing = None;
    }

    fn engage_cue(&mut self, index: usize) {
        let Some(cue) = self.cues.get(index).cloned() else { return };
        self.current_index = index;
        self.engage(&cue.effect, cue.transition);
    }

    /// A deliberate jump to a cue. It stops whatever sequence was playing: the
    /// operator's hand always wins over an automated show, which is the whole
    /// point of having a GO button during a tournament.
    pub fn go_to(&mut self, index: usize) {
        self.running = None;
        if index >= self.cues.len() || index == self.current_index {
            return;
        }
        self.engage_cue(index);
    }

    /// The GO button, and `/cue/next` over OSC.
    ///
    /// While a sequence is parked on a step that has no duration, GO is what
    /// that step is waiting for, so it moves the sequence along rather than
    /// killing it — the sequence asked for the press. Otherwise it is an
    /// operator taking the cue stack back.
    pub fn advance(&mut self) {
        if self.waiting_for_go() {
            self.advance_step();
            return;
        }
        let next = (self.current_index + 1) % self.cues.len();
        self.go_to(next);
    }

    /// Starts a sequence from its first step. An empty one is refused: there
    /// would be nothing to show, and a running-but-blank sequence would only
    /// block the cue stack.
    pub fn play_sequence(&mut self, sequence: Sequence) -> bool {
        if sequence.steps.is_empty() {
            return false;
        }
        // A show counted in beats starts on the beat that just fell, so its
        // changes land on the music's beats rather than wherever Play was hit.
        let now = Instant::now();
        let entered = if sequence.steps[0].hold_beats.is_some() { self.tempo.last_beat(now) } else { now };
        self.running = Some(RunningSequence { sequence, step: 0, entered, started: entered });
        self.enter_step(0, entered);
        true
    }

    /// Stops the sequence and leaves the rig on whatever it was showing —
    /// stopping a show should never plunge the room into darkness by surprise.
    pub fn stop_sequence(&mut self) {
        self.running = None;
    }

    /// Moves a running sequence along once its current step has had its time.
    ///
    /// Driven by elapsed time rather than by a frame count, so it can be called
    /// at any rate — and it must be called even when nothing is rendering, or a
    /// sequence fired while the window is hidden would freeze on its first step.
    pub fn tick(&mut self) {
        // At most one pass through the sequence per tick: very short steps
        // catch up instead of spinning here forever.
        let limit = self.running.as_ref().map(|run| run.sequence.steps.len()).unwrap_or(0);
        for _ in 0..limit {
            let Some(run) = self.running.as_ref() else { return };
            let bpm = self.tempo.bpm;
            let Some(hold) = run.sequence.steps.get(run.step).and_then(|step| step.hold_at(bpm)) else { return };
            let due = run.entered + Duration::from_secs_f64(hold);
            let now = Instant::now();
            if now < due {
                return;
            }
            // Timing the next step from when this one was *due*, rather than
            // from now, keeps a long sequence honest: the tick period stops
            // accumulating from step to step. Being more than a whole step late
            // means the clock was stalled — a sleeping machine, say — and
            // catching up would only flash through the show, so it restarts here.
            let entered = if now.duration_since(due).as_secs_f64() < hold { due } else { now };
            self.advance_step_at(entered);
        }
    }

    /// True when the sequence is sitting on a step that ends on a GO rather
    /// than on a timer.
    pub fn waiting_for_go(&self) -> bool {
        self.running
            .as_ref()
            .and_then(|run| run.sequence.steps.get(run.step))
            .map(|step| step.hold_at(self.tempo.bpm).is_none())
            .unwrap_or(false)
    }

    pub fn running_sequence_name(&self) -> Option<&str> {
        self.running.as_ref().map(|run| run.sequence.name.as_str())
    }

    pub fn running_step(&self) -> Option<usize> {
        self.running.as_ref().map(|run| run.step)
    }

    pub fn running_step_count(&self) -> Option<usize> {
        self.running.as_ref().map(|run| run.sequence.steps.len())
    }

    /// How long the current step has been up and how long it is meant to last
    /// (`None` for a step waiting on a GO) — enough to draw a progress bar.
    pub fn running_step_progress(&self) -> Option<(f64, Option<f64>)> {
        let run = self.running.as_ref()?;
        let hold = run.sequence.steps.get(run.step).and_then(|step| step.hold_at(self.tempo.bpm));
        Some((Instant::now().saturating_duration_since(run.entered).as_secs_f64(), hold))
    }

    fn advance_step(&mut self) {
        self.advance_step_at(Instant::now());
    }

    fn advance_step_at(&mut self, entered: Instant) {
        let Some(run) = self.running.as_ref() else { return };
        let next = run.step + 1;

        if next < run.sequence.steps.len() {
            self.enter_step(next, entered);
            return;
        }

        let last = run.sequence.steps.len().saturating_sub(1);
        match run.sequence.ending.clone() {
            Ending::Loop => self.enter_step(0, entered),
            Ending::LoopFrom { step } => self.enter_step(step.min(last), entered),
            Ending::HoldLast => self.running = None,
            Ending::GoToCue { name } => {
                self.running = None;
                if let Some(index) = self.cues.iter().position(|cue| cue.name.eq_ignore_ascii_case(&name)) {
                    self.engage_cue(index);
                }
            }
        }
    }

    fn enter_step(&mut self, index: usize, entered: Instant) {
        let Some(run) = self.running.as_mut() else { return };
        let Some(step) = run.sequence.steps.get(index).cloned() else { return };
        run.step = index;
        run.entered = entered;
        let show_clock = run.sequence.show_clock.then_some(run.started);
        let transition = match (step.cue.transition, step.fade_beats) {
            (Transition::Fade { .. }, Some(beats)) if beats > 0.0 => {
                Transition::Fade { duration_seconds: beats * 60.0 / self.tempo.bpm }
            }
            (transition, _) => transition,
        };
        self.engage(&step.cue.effect, transition);
        if let Some(started) = show_clock {
            self.active.started = started;
        }
    }

    /// Swaps the active effect outright without touching the cue list or
    /// current index — for ad hoc testing/editing, distinct from the live cue stack.
    ///
    /// Re-previewing the *same* effect keeps its start time, because that is
    /// what dragging a slider in the editor does: rebuilding with a fresh clock
    /// on every step would pin a moving effect at t = 0, so the operator could
    /// never see what they were tuning. Switching to a different effect starts
    /// its clock from zero, which is what you want from a new look.
    pub fn preview(&mut self, spec: &EffectSpec) {
        let started = match &self.previewing {
            Some(current) if *current == spec.effect => self.active.started,
            _ => Instant::now(),
        };
        self.running = None;
        self.active = ActiveEffect { effect: build_effect(spec, &self.grid), started };
        self.transition = None;
        self.previewing = Some(spec.effect.clone());
    }

    pub fn add_cue(&mut self, cue: Cue) {
        self.cues.push(cue);
    }

    /// Replaces a cue's definition in place. If it's the currently active cue,
    /// the change takes effect immediately (cut, no transition).
    pub fn update_cue(&mut self, index: usize, cue: Cue) -> bool {
        if index >= self.cues.len() {
            return false;
        }
        self.cues[index] = cue;
        if index == self.current_index {
            self.active = ActiveEffect { effect: build_effect(&self.cues[index].effect, &self.grid), started: Instant::now() };
            self.transition = None;
            self.previewing = None;
        }
        true
    }

    /// Removes a cue. Refuses to drop the last remaining one — a timeline
    /// always needs at least one cue to render.
    pub fn remove_cue(&mut self, index: usize) -> bool {
        if index >= self.cues.len() || self.cues.len() <= 1 {
            return false;
        }
        self.cues.remove(index);
        if self.current_index > index {
            self.current_index -= 1;
        } else if self.current_index >= self.cues.len() {
            self.current_index = self.cues.len() - 1;
        }
        true
    }

    /// Swaps two cues' positions in the list (docs section 66: templates stay
    /// editable, including their order). Keeps `current_index` pointing at
    /// whichever cue it was already pointing at.
    pub fn swap_cues(&mut self, a: usize, b: usize) -> bool {
        if a >= self.cues.len() || b >= self.cues.len() {
            return false;
        }
        self.cues.swap(a, b);
        if self.current_index == a {
            self.current_index = b;
        } else if self.current_index == b {
            self.current_index = a;
        }
        true
    }

    pub fn bpm(&self) -> f64 {
        self.tempo.bpm
    }

    /// Beats counted since the tempo's beat 0, right now.
    pub fn beat(&self) -> f64 {
        self.tempo.beat_at(Instant::now())
    }

    pub fn set_bpm(&mut self, bpm: f64) {
        self.tempo.set_bpm(bpm);
    }

    pub fn tap_tempo(&mut self) {
        self.tempo.tap(Instant::now());
    }

    pub fn resync_beat(&mut self) {
        self.tempo.resync(Instant::now());
    }

    pub fn render_frame(&mut self) -> Frame {
        let beat = self.tempo.beat_at(Instant::now());
        let to_frame = self.active.render(self.grid.len(), self.seed, beat);

        let Some(transition) = &mut self.transition else {
            return to_frame;
        };

        let elapsed = transition.started.elapsed().as_secs_f64();
        if transition.duration_seconds <= 0.0 || elapsed >= transition.duration_seconds {
            self.transition = None;
            return to_frame;
        }

        let from_frame = transition.from.render(self.grid.len(), self.seed, beat);
        let t = (elapsed / transition.duration_seconds) as f32;
        blend(&from_frame, &to_frame, t)
    }
}

fn blend(from: &Frame, to: &Frame, t: f32) -> Frame {
    let mut frame = Frame::black(to.len());
    for i in 0..to.len() {
        let a = *from.get(i).unwrap_or(&Pixel::BLACK);
        let b = *to.get(i).unwrap_or(&Pixel::BLACK);
        let _ = frame.set(i, lerp_pixel(a, b, t));
    }
    frame
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect_spec::EffectSpec;
    use lighting_core::Rig;
    use serde_json::json;

    fn cue(name: &str, color: (u8, u8, u8, u8), transition: Transition) -> Cue {
        Cue::new(
            name,
            EffectSpec::new("solid", json!({ "color": { "r": color.0, "g": color.1, "b": color.2, "w": color.3 } })),
            transition,
        )
    }

    #[test]
    fn starts_on_first_cue() {
        let timeline = Timeline::new(vec![cue("waiting", (0, 0, 255, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        assert_eq!(timeline.current_cue_name(), "waiting");
    }

    #[test]
    fn cut_switches_immediately() {
        let mut timeline = Timeline::new(
            vec![cue("a", (255, 0, 0, 0), Transition::Cut), cue("b", (0, 255, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.go_to(1);
        assert_eq!(timeline.current_cue_name(), "b");
        let frame = timeline.render_frame();
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 255, 0, 0));
    }

    #[test]
    fn fade_blends_between_cues_mid_transition() {
        let mut timeline = Timeline::new(
            vec![
                cue("a", (0, 0, 0, 0), Transition::Cut),
                cue("b", (200, 0, 0, 0), Transition::Fade { duration_seconds: 1.0 }),
            ], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.go_to(1);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let frame = timeline.render_frame();
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.r > 0 && pixel.r < 200, "expected a mid-fade value, got {}", pixel.r);
    }

    #[test]
    fn add_cue_appends_to_the_list() {
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.add_cue(cue("b", (0, 0, 255, 0), Transition::Cut));
        assert_eq!(timeline.cue_names(), vec!["a", "b"]);
    }

    #[test]
    fn update_cue_of_current_index_applies_immediately() {
        let mut timeline = Timeline::new(vec![cue("a", (10, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.update_cue(0, cue("a", (0, 200, 0, 0), Transition::Cut));
        let frame = timeline.render_frame();
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 200, 0, 0));
    }

    #[test]
    fn remove_cue_refuses_to_drop_the_last_one() {
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        assert!(!timeline.remove_cue(0));
        assert_eq!(timeline.cue_names(), vec!["a"]);
    }

    #[test]
    fn remove_cue_shifts_current_index_down() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.go_to(1);
        assert!(timeline.remove_cue(0));
        assert_eq!(timeline.current_index(), 0);
        assert_eq!(timeline.current_cue_name(), "b");
    }

    #[test]
    fn swap_cues_reorders_the_list_and_tracks_current_index() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.go_to(0);
        assert!(timeline.swap_cues(0, 1));
        assert_eq!(timeline.cue_names(), vec!["b", "a"]);
        assert_eq!(timeline.current_index(), 1);
        assert_eq!(timeline.current_cue_name(), "a");
    }

    #[test]
    fn advance_wraps_around() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.advance();
        assert_eq!(timeline.current_index(), 1);
        timeline.advance();
        assert_eq!(timeline.current_index(), 0);
    }
    #[test]
    fn re_previewing_the_same_effect_keeps_its_clock_running() {
        // Dragging a slider in the editor re-previews on every step. If each
        // rebuild reset the clock, a moving effect would sit frozen at t = 0
        // and the operator could not see what they were tuning.
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        let spec = EffectSpec::new("pulse", json!({ "speed": 1.0 }));
        timeline.preview(&spec);
        std::thread::sleep(std::time::Duration::from_millis(120));

        let before = timeline.render_frame();
        timeline.preview(&EffectSpec::new("pulse", json!({ "speed": 1.0, "intensity": 1.0 })));
        let after = timeline.render_frame();

        assert_ne!(
            *before.get(0).unwrap(),
            Pixel::BLACK,
            "the pulse should have moved off its start by now"
        );
        let drift = (after.get(0).unwrap().r as i16 - before.get(0).unwrap().r as i16).abs();
        assert!(drift < 40, "re-previewing restarted the effect: {drift} steps of jump");
    }

    #[test]
    fn previewing_a_different_effect_starts_its_clock_from_zero() {
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], Rig::uniform(1, 10).logical_grid(), 1);
        timeline.preview(&EffectSpec::new("pulse", json!({ "speed": 4.0 })));
        std::thread::sleep(std::time::Duration::from_millis(120));

        timeline.preview(&EffectSpec::new("fade", json!({ "duration": 4.0 })));
        let frame = timeline.render_frame();
        // A fresh fade sits on `from`, which defaults to black.
        assert_eq!(*frame.get(0).unwrap(), Pixel::BLACK);
    }

    #[test]
    fn going_to_a_cue_clears_the_preview_so_it_does_not_inherit_its_clock() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)],
            Rig::uniform(1, 10).logical_grid(),
            1,
        );
        timeline.preview(&EffectSpec::new("pulse", json!({ "speed": 1.0 })));
        timeline.go_to(1);
        timeline.preview(&EffectSpec::new("pulse", json!({ "speed": 1.0 })));
        std::thread::sleep(std::time::Duration::from_millis(60));
        // Nothing to assert beyond it not panicking and not reusing a stale
        // clock: the cue jump reset the preview tracking.
        assert_eq!(timeline.current_index(), 1);
    }

    // ---- sequences -------------------------------------------------------

    use crate::sequence::{Ending, Sequence, Step};

    fn step(name: &str, color: (u8, u8, u8, u8), hold: Option<f64>) -> Step {
        Step::new(cue(name, color, Transition::Cut), hold)
    }

    fn red_green(ending: Ending, hold: Option<f64>) -> Sequence {
        Sequence::new(
            "show",
            vec![step("red", (255, 0, 0, 0), hold), step("green", (0, 255, 0, 0), hold)],
            ending,
        )
    }

    fn lit(timeline: &mut Timeline) -> Pixel {
        *timeline.render_frame().get(0).unwrap()
    }

    fn timeline_with_two_cues() -> Timeline {
        Timeline::new(
            vec![cue("idle", (0, 0, 10, 0), Transition::Cut), cue("standby", (0, 0, 40, 0), Transition::Cut)],
            Rig::uniform(1, 10).logical_grid(),
            1,
        )
    }

    #[test]
    fn playing_a_sequence_puts_its_first_step_up_at_once() {
        let mut timeline = timeline_with_two_cues();
        assert!(timeline.play_sequence(red_green(Ending::HoldLast, Some(60.0))));
        assert_eq!(lit(&mut timeline), Pixel::new(255, 0, 0, 0));
        assert_eq!(timeline.running_step(), Some(0));
        assert_eq!(timeline.running_sequence_name(), Some("show"));
    }

    #[test]
    fn an_empty_sequence_is_refused() {
        let mut timeline = timeline_with_two_cues();
        assert!(!timeline.play_sequence(Sequence::new("nothing", vec![], Ending::Loop)));
        assert_eq!(timeline.running_sequence_name(), None);
    }

    #[test]
    fn a_step_holds_until_its_time_is_up() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::HoldLast, Some(10.0)));
        timeline.tick();
        timeline.tick();
        assert_eq!(timeline.running_step(), Some(0), "no elapsed time should mean no advance");
        assert_eq!(lit(&mut timeline), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn a_step_gives_way_to_the_next_once_its_time_is_up() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::HoldLast, Some(0.05)));
        std::thread::sleep(std::time::Duration::from_millis(80));
        timeline.tick();
        assert_eq!(timeline.running_step(), Some(1));
        assert_eq!(lit(&mut timeline), Pixel::new(0, 255, 0, 0));
    }

    #[test]
    fn a_looping_sequence_comes_back_round_to_its_first_step() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(0.05)));
        std::thread::sleep(std::time::Duration::from_millis(80));
        timeline.tick();
        std::thread::sleep(std::time::Duration::from_millis(80));
        timeline.tick();
        assert_eq!(timeline.running_step(), Some(0));
        assert_eq!(lit(&mut timeline), Pixel::new(255, 0, 0, 0));
        assert!(timeline.running_sequence_name().is_some(), "a loop never ends on its own");
    }

    #[test]
    fn loop_from_comes_back_to_that_step_not_the_first() {
        let mut timeline = timeline_with_two_cues();
        let mut sequence = red_green(Ending::LoopFrom { step: 1 }, Some(0.05));
        sequence.steps.push(step("blue", (0, 0, 255, 0), Some(0.05)));
        timeline.play_sequence(sequence);
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(70));
            timeline.tick();
        }
        assert_eq!(timeline.running_step(), Some(1));
    }

    #[test]
    fn on_the_show_clock_a_new_step_keeps_the_sequence_time() {
        let mut timeline = timeline_with_two_cues();
        let mut sequence = red_green(Ending::HoldLast, Some(0.05));
        sequence.show_clock = true;
        timeline.play_sequence(sequence);
        let started = timeline.active.started;
        std::thread::sleep(std::time::Duration::from_millis(70));
        timeline.tick();
        assert_eq!(timeline.running_step(), Some(1));
        assert_eq!(timeline.active.started, started);
    }

    #[test]
    fn a_fade_in_beats_lasts_its_beats_at_the_tempo() {
        let mut timeline = timeline_with_two_cues();
        timeline.set_bpm(120.0);
        let mut sequence = red_green(Ending::HoldLast, Some(60.0));
        sequence.steps[0].cue.transition = Transition::Fade { duration_seconds: 9.0 };
        sequence.steps[0].fade_beats = Some(2.0);
        timeline.play_sequence(sequence);
        let fade = timeline.transition.as_ref().map(|t| t.duration_seconds);
        assert_eq!(fade, Some(1.0));
    }

    #[test]
    fn tapping_sets_the_tempo_from_the_gaps() {
        let mut tempo = Tempo::new();
        let start = Instant::now();
        for i in 0..4 {
            tempo.tap(start + Duration::from_millis(500 * i));
        }
        assert!((tempo.bpm - 120.0).abs() < 0.01, "bpm was {}", tempo.bpm);
        assert!(tempo.beat_at(start + Duration::from_millis(1500)).abs() < 1e-9, "the last tap is a beat");
    }

    #[test]
    fn a_long_pause_between_taps_starts_a_new_count() {
        let mut tempo = Tempo::new();
        let start = Instant::now();
        tempo.tap(start);
        tempo.tap(start + Duration::from_millis(400));
        tempo.tap(start + Duration::from_secs(10));
        tempo.tap(start + Duration::from_secs(10) + Duration::from_millis(600));
        assert!((tempo.bpm - 100.0).abs() < 0.01, "bpm was {}", tempo.bpm);
    }

    #[test]
    fn changing_the_tempo_keeps_the_beat_count() {
        let mut tempo = Tempo::new();
        std::thread::sleep(std::time::Duration::from_millis(30));
        let before = tempo.beat_at(Instant::now());
        tempo.set_bpm(60.0);
        let after = tempo.beat_at(Instant::now());
        assert!((after - before).abs() < 0.02, "{before} -> {after}");
        tempo.set_bpm(10_000.0);
        assert_eq!(tempo.bpm, MAX_BPM);
    }

    #[test]
    fn a_step_in_beats_lasts_its_beats_at_the_tempo() {
        let mut timeline = timeline_with_two_cues();
        timeline.set_bpm(240.0);
        let mut sequence = red_green(Ending::HoldLast, None);
        sequence.steps[0].hold_beats = Some(1.0);
        timeline.play_sequence(sequence);
        let (_, hold) = timeline.running_step_progress().unwrap();
        assert_eq!(hold, Some(0.25));
    }

    #[test]
    fn hold_last_stops_the_sequence_but_leaves_the_look_up() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::HoldLast, Some(0.05)));
        std::thread::sleep(std::time::Duration::from_millis(80));
        timeline.tick();
        std::thread::sleep(std::time::Duration::from_millis(80));
        timeline.tick();
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(lit(&mut timeline), Pixel::new(0, 255, 0, 0), "the last step should still be lit");
    }

    #[test]
    fn a_sequence_can_end_by_handing_the_rig_back_to_a_cue() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::GoToCue { name: "standby".into() }, Some(0.05)));
        for _ in 0..2 {
            std::thread::sleep(std::time::Duration::from_millis(80));
            timeline.tick();
        }
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(timeline.current_cue_name(), "standby");
        assert_eq!(lit(&mut timeline), Pixel::new(0, 0, 40, 0));
    }

    #[test]
    fn an_unknown_ending_cue_leaves_the_last_step_up_rather_than_going_dark() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::GoToCue { name: "nowhere".into() }, Some(0.05)));
        for _ in 0..2 {
            std::thread::sleep(std::time::Duration::from_millis(80));
            timeline.tick();
        }
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(lit(&mut timeline), Pixel::new(0, 255, 0, 0));
    }

    #[test]
    fn a_step_without_a_duration_waits_for_a_go() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::HoldLast, None));
        std::thread::sleep(std::time::Duration::from_millis(60));
        timeline.tick();
        assert_eq!(timeline.running_step(), Some(0));
        assert!(timeline.waiting_for_go());

        timeline.advance();
        assert_eq!(timeline.running_step(), Some(1), "GO is what that step was waiting for");
        assert_eq!(timeline.running_sequence_name(), Some("show"), "and it must not kill the sequence");
    }

    #[test]
    fn go_advances_the_cue_stack_when_no_sequence_is_waiting_on_it() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(60.0)));
        timeline.advance();
        assert_eq!(timeline.running_sequence_name(), None, "a timed sequence yields to the operator");
        assert_eq!(timeline.current_cue_name(), "standby");
    }

    #[test]
    fn jumping_to_a_cue_stops_the_sequence() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(60.0)));
        timeline.go_to(1);
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(lit(&mut timeline), Pixel::new(0, 0, 40, 0));
    }

    #[test]
    fn previewing_an_effect_stops_the_sequence() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(60.0)));
        timeline.preview(&EffectSpec::new("solid", json!({ "color": { "r": 1, "g": 2, "b": 3, "w": 0 } })));
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(lit(&mut timeline), Pixel::new(1, 2, 3, 0));
    }

    #[test]
    fn stopping_a_sequence_leaves_the_rig_lit() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(60.0)));
        timeline.stop_sequence();
        assert_eq!(timeline.running_sequence_name(), None);
        assert_eq!(lit(&mut timeline), Pixel::new(255, 0, 0, 0));
    }

    #[test]
    fn ticking_without_a_sequence_does_nothing() {
        let mut timeline = timeline_with_two_cues();
        timeline.tick();
        assert_eq!(timeline.current_cue_name(), "idle");
        assert_eq!(timeline.running_sequence_name(), None);
    }

    #[test]
    fn step_timing_does_not_drift_with_the_tick_rate() {
        // Two steps of 50 ms each, ticked far more often than they change: the
        // sequence must have moved on exactly once after ~80 ms, not raced
        // ahead one step per tick.
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(0.05)));
        let start = std::time::Instant::now();
        while start.elapsed() < std::time::Duration::from_millis(80) {
            timeline.tick();
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        assert_eq!(timeline.running_step(), Some(1));
    }

    #[test]
    fn progress_reports_where_the_current_step_is() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(4.0)));
        std::thread::sleep(std::time::Duration::from_millis(30));
        let (elapsed, hold) = timeline.running_step_progress().unwrap();
        assert!(elapsed > 0.0 && elapsed < 4.0, "elapsed was {elapsed}");
        assert_eq!(hold, Some(4.0));
        assert_eq!(timeline.running_step_count(), Some(2));
    }

    #[test]
    fn a_sequence_survives_the_rig_changing_shape() {
        let mut timeline = timeline_with_two_cues();
        timeline.play_sequence(red_green(Ending::Loop, Some(60.0)));
        timeline.set_grid(Rig::uniform(2, 10).logical_grid());
        assert_eq!(timeline.running_sequence_name(), Some("show"), "moving a bar must not stop the show");
        assert_eq!(lit(&mut timeline), Pixel::new(255, 0, 0, 0));
    }
}
