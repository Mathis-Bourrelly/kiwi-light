use std::time::Instant;

use lighting_core::{Frame, Pixel};
use lighting_effects::{lerp_pixel, Effect, RenderContext};

use crate::cue::{Cue, Transition};
use crate::effect_spec::{build_effect, EffectSpec};

struct ActiveEffect {
    effect: Box<dyn Effect + Send>,
    started: Instant,
}

impl ActiveEffect {
    fn render(&mut self, total_pixels: usize, seed: u64) -> Frame {
        let ctx = RenderContext { total_pixels, time_seconds: self.started.elapsed().as_secs_f64(), frame_index: 0, seed };
        let mut frame = Frame::black(total_pixels);
        self.effect.render(&ctx, &mut frame);
        frame
    }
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
    pixels_per_bar: usize,
    total_pixels: usize,
    seed: u64,
}

impl Timeline {
    pub fn new(cues: Vec<Cue>, pixels_per_bar: usize, total_pixels: usize, seed: u64) -> Self {
        assert!(!cues.is_empty(), "a timeline needs at least one cue");
        let active = ActiveEffect { effect: build_effect(&cues[0].effect, pixels_per_bar), started: Instant::now() };
        Self { cues, current_index: 0, active, transition: None, pixels_per_bar, total_pixels, seed }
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

    pub fn go_to(&mut self, index: usize) {
        if index >= self.cues.len() || index == self.current_index {
            return;
        }

        let next_active = ActiveEffect { effect: build_effect(&self.cues[index].effect, self.pixels_per_bar), started: Instant::now() };

        match self.cues[index].transition {
            Transition::Cut => {
                self.active = next_active;
                self.transition = None;
            }
            Transition::Fade { duration_seconds } => {
                let previous = std::mem::replace(&mut self.active, next_active);
                self.transition = Some(TransitionState { from: previous, duration_seconds, started: Instant::now() });
            }
        }
        self.current_index = index;
    }

    pub fn advance(&mut self) {
        let next = (self.current_index + 1) % self.cues.len();
        self.go_to(next);
    }

    /// Swaps the active effect outright without touching the cue list or
    /// current index — for ad hoc testing/editing, distinct from the live cue stack.
    pub fn preview(&mut self, spec: &EffectSpec) {
        self.active = ActiveEffect { effect: build_effect(spec, self.pixels_per_bar), started: Instant::now() };
        self.transition = None;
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
            self.active = ActiveEffect { effect: build_effect(&self.cues[index].effect, self.pixels_per_bar), started: Instant::now() };
            self.transition = None;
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

    pub fn render_frame(&mut self) -> Frame {
        let to_frame = self.active.render(self.total_pixels, self.seed);

        let Some(transition) = &mut self.transition else {
            return to_frame;
        };

        let elapsed = transition.started.elapsed().as_secs_f64();
        if transition.duration_seconds <= 0.0 || elapsed >= transition.duration_seconds {
            self.transition = None;
            return to_frame;
        }

        let from_frame = transition.from.render(self.total_pixels, self.seed);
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
        let timeline = Timeline::new(vec![cue("waiting", (0, 0, 255, 0), Transition::Cut)], 60, 10, 1);
        assert_eq!(timeline.current_cue_name(), "waiting");
    }

    #[test]
    fn cut_switches_immediately() {
        let mut timeline = Timeline::new(
            vec![cue("a", (255, 0, 0, 0), Transition::Cut), cue("b", (0, 255, 0, 0), Transition::Cut)],
            60,
            10,
            1,
        );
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
            ],
            60,
            10,
            1,
        );
        timeline.go_to(1);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let frame = timeline.render_frame();
        let pixel = *frame.get(0).unwrap();
        assert!(pixel.r > 0 && pixel.r < 200, "expected a mid-fade value, got {}", pixel.r);
    }

    #[test]
    fn add_cue_appends_to_the_list() {
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], 60, 10, 1);
        timeline.add_cue(cue("b", (0, 0, 255, 0), Transition::Cut));
        assert_eq!(timeline.cue_names(), vec!["a", "b"]);
    }

    #[test]
    fn update_cue_of_current_index_applies_immediately() {
        let mut timeline = Timeline::new(vec![cue("a", (10, 0, 0, 0), Transition::Cut)], 60, 10, 1);
        timeline.update_cue(0, cue("a", (0, 200, 0, 0), Transition::Cut));
        let frame = timeline.render_frame();
        assert_eq!(*frame.get(0).unwrap(), Pixel::new(0, 200, 0, 0));
    }

    #[test]
    fn remove_cue_refuses_to_drop_the_last_one() {
        let mut timeline = Timeline::new(vec![cue("a", (0, 0, 0, 0), Transition::Cut)], 60, 10, 1);
        assert!(!timeline.remove_cue(0));
        assert_eq!(timeline.cue_names(), vec!["a"]);
    }

    #[test]
    fn remove_cue_shifts_current_index_down() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)],
            60,
            10,
            1,
        );
        timeline.go_to(1);
        assert!(timeline.remove_cue(0));
        assert_eq!(timeline.current_index(), 0);
        assert_eq!(timeline.current_cue_name(), "b");
    }

    #[test]
    fn swap_cues_reorders_the_list_and_tracks_current_index() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)],
            60,
            10,
            1,
        );
        timeline.go_to(0);
        assert!(timeline.swap_cues(0, 1));
        assert_eq!(timeline.cue_names(), vec!["b", "a"]);
        assert_eq!(timeline.current_index(), 1);
        assert_eq!(timeline.current_cue_name(), "a");
    }

    #[test]
    fn advance_wraps_around() {
        let mut timeline = Timeline::new(
            vec![cue("a", (0, 0, 0, 0), Transition::Cut), cue("b", (0, 0, 0, 0), Transition::Cut)],
            60,
            10,
            1,
        );
        timeline.advance();
        assert_eq!(timeline.current_index(), 1);
        timeline.advance();
        assert_eq!(timeline.current_index(), 0);
    }
}
