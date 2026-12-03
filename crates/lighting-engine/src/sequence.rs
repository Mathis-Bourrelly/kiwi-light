use serde::{Deserialize, Serialize};

use crate::cue::Cue;

/// What a sequence does once its last step has had its time.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Ending {
    /// Back to the first step, forever — the usual choice for an ambience that
    /// has to hold a whole match.
    Loop,
    /// Stays on the last step's look.
    HoldLast,
    /// Falls back to a named cue, so a sequence can end by handing the rig back
    /// to the show's idle state.
    GoToCue { name: String },
    /// Back to a step other than the first: an intro that plays once, then a
    /// loop of the rest. What a wire back into the middle of a node graph is.
    LoopFrom { step: usize },
}

/// One step of a sequence: a cue, plus how long to stay on it.
///
/// A step deliberately *is* a cue rather than a parallel kind of object. A cue
/// already carries "which effect, and how to come into it"; the only thing it
/// lacked for an automated show was "and for how long". Keeping it that way
/// means presets, the effect editor and transitions all work inside a sequence
/// without a second code path.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Step {
    #[serde(flatten)]
    pub cue: Cue,
    /// `None` waits for a manual GO instead of timing out — a semi-automatic
    /// sequence that runs itself up to a point and then holds for the operator.
    #[serde(default)]
    pub hold_seconds: Option<f64>,
    /// A length in beats of the show's tempo instead, so the step follows the
    /// music when the tempo changes. Wins over `hold_seconds` when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hold_beats: Option<f64>,
    /// A fade in beats instead of the transition's seconds, so it keeps time
    /// with the music. Only used when the transition is a fade.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fade_beats: Option<f64>,
}

impl Step {
    pub fn new(cue: Cue, hold_seconds: Option<f64>) -> Self {
        Self { cue, hold_seconds, hold_beats: None, fade_beats: None }
    }

    /// A step that lasts a number of beats rather than seconds.
    pub fn in_beats(cue: Cue, beats: f64) -> Self {
        Self { cue, hold_seconds: None, hold_beats: Some(beats), fade_beats: None }
    }

    /// How long the step lasts at this tempo, in seconds; `None` waits for GO.
    pub fn hold_at(&self, bpm: f64) -> Option<f64> {
        match self.hold_beats.filter(|beats| *beats > 0.0) {
            Some(beats) if bpm > 0.0 => Some(beats * 60.0 / bpm),
            _ => self.hold(),
        }
    }

    /// A hold of zero or less would spin the player, so it counts as "no wait
    /// at all is not a thing" — the shortest real step is a single tick.
    pub fn hold(&self) -> Option<f64> {
        self.hold_seconds.filter(|seconds| *seconds > 0.0)
    }
}

/// A named, ordered light show: the thing an OBS scene change fires off.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Sequence {
    pub name: String,
    pub steps: Vec<Step>,
    pub ending: Ending,
    /// The node graph this sequence was built from in the node editor, kept
    /// as the editor wrote it. The engine never reads it: it plays `steps`,
    /// which the editor compiles from the graph on every change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<serde_json::Value>,
    /// Every step runs on the show's clock rather than starting its own: a
    /// timeline cut into segments where a look spans several of them, and
    /// must not restart at each cut.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub show_clock: bool,
}

impl Sequence {
    pub fn new(name: impl Into<String>, steps: Vec<Step>, ending: Ending) -> Self {
        Self { name: name.into(), steps, ending, graph: None, show_clock: false }
    }

    pub fn total_seconds(&self) -> Option<f64> {
        self.steps.iter().map(|step| step.hold()).sum::<Option<f64>>()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::Transition;
    use crate::effect_spec::EffectSpec;
    use serde_json::{json, Value};

    fn step(name: &str, hold: Option<f64>) -> Step {
        Step::new(Cue::new(name, EffectSpec::new("solid", Value::Null), Transition::Cut), hold)
    }

    #[test]
    fn a_step_serializes_as_a_cue_with_a_duration() {
        let encoded = serde_json::to_value(step("intro", Some(4.0))).unwrap();
        assert_eq!(encoded["name"], json!("intro"));
        assert_eq!(encoded["effect"]["effect"], json!("solid"));
        assert_eq!(encoded["hold_seconds"], json!(4.0));
    }

    #[test]
    fn a_step_saved_without_a_duration_reads_back_as_a_manual_hold() {
        let decoded: Step =
            serde_json::from_value(json!({ "name": "hold", "effect": { "effect": "solid" }, "transition": { "type": "cut" } }))
                .unwrap();
        assert_eq!(decoded.hold(), None);
    }

    #[test]
    fn a_step_in_beats_follows_the_tempo() {
        let mut beats = step("drop", Some(10.0));
        beats.hold_beats = Some(8.0);
        assert_eq!(beats.hold_at(120.0), Some(4.0));
        assert_eq!(beats.hold_at(60.0), Some(8.0));
        assert_eq!(step("plain", Some(3.0)).hold_at(120.0), Some(3.0));
    }

    #[test]
    fn a_sequence_without_a_graph_saves_without_one() {
        let encoded = serde_json::to_value(Sequence::new("s", vec![step("a", Some(1.0))], Ending::Loop)).unwrap();
        assert!(encoded.get("graph").is_none());
        assert!(encoded["steps"][0].get("hold_beats").is_none());
    }

    #[test]
    fn a_hold_of_zero_is_not_a_hold() {
        assert_eq!(step("blink", Some(0.0)).hold(), None);
        assert_eq!(step("blink", Some(-1.0)).hold(), None);
    }

    #[test]
    fn total_seconds_is_unknown_when_a_step_waits_for_the_operator() {
        let timed = Sequence::new("timed", vec![step("a", Some(2.0)), step("b", Some(3.0))], Ending::Loop);
        assert_eq!(timed.total_seconds(), Some(5.0));

        let manual = Sequence::new("manual", vec![step("a", Some(2.0)), step("b", None)], Ending::HoldLast);
        assert_eq!(manual.total_seconds(), None);
    }
}
