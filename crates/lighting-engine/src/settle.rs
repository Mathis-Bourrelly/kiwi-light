//! Brings a show saved by an older version up to date as it is read.
//!
//! Shows used to keep time in beats of a tempo the operator tapped in. Time
//! is now counted in seconds, so everything that was counted in beats is
//! turned into seconds at the 120 BPM those shows were made at — they play
//! exactly as before:
//!  - a step's length and its fade;
//!  - an effect held "on the beat" gets the speed that made the same move
//!    in the same time;
//!  - a modifier's "every so many beats";
//!  - a look made to hit on the beat is that look, plain.

use serde_json::{json, Value};

use crate::cue::Cue;
use crate::effect_spec::EffectSpec;
use crate::preset::Preset;
use crate::sequence::Sequence;

/// Seconds in a beat at the tempo old shows were made at.
pub const SECONDS_PER_BEAT: f64 = 0.5;

/// How many moves one cycle of an effect holds: a bounce's cycle is a round
/// trip, two sweeps.
fn moves_per_cycle(effect: &str) -> f64 {
    if effect == "bounce" {
        2.0
    } else {
        1.0
    }
}

pub fn settle_spec(spec: &mut EffectSpec) {
    let mut value = json!({ "effect": spec.effect, "params": spec.params });
    settle_value(&mut value);
    spec.effect = value["effect"].as_str().unwrap_or("solid").to_string();
    spec.params = value["params"].take();
}

/// Every effect in a look, however deep: anything with an `effect` name and
/// its `params`.
fn settle_value(value: &mut Value) {
    if let Value::Object(map) = value {
        // A look that hit on the beat becomes the look it hit with.
        while map.get("effect").and_then(Value::as_str) == Some("beat") {
            let look = map.get("params").and_then(|p| p.get("look")).cloned().unwrap_or_else(|| json!({ "effect": "solid" }));
            map.insert("effect".into(), look.get("effect").cloned().unwrap_or(json!("solid")));
            map.insert("params".into(), look.get("params").cloned().unwrap_or(Value::Null));
        }
        let effect = map.get("effect").and_then(Value::as_str).map(str::to_string);
        if let (Some(effect), Some(Value::Object(params))) = (effect, map.get_mut("params")) {
            if let Some(beats) = params.remove("sync").and_then(|v| v.as_f64()).filter(|b| *b > 0.0) {
                let seconds = beats * SECONDS_PER_BEAT;
                let speed = 1.0 / (seconds * moves_per_cycle(&effect));
                let key = ["speed", "rate", "frequency"].into_iter().find(|k| params.contains_key(*k)).unwrap_or("speed");
                let sign = params.get(key).and_then(Value::as_f64).map(|v| if v < 0.0 { -1.0 } else { 1.0 }).unwrap_or(1.0);
                params.insert(key.into(), json!(sign * speed));
            }
            if effect == "modulate" {
                for binding in params.get_mut("bindings").and_then(Value::as_array_mut).into_iter().flatten() {
                    if let Some(source) = binding.get_mut("source").and_then(Value::as_object_mut) {
                        let every = source.get("every").and_then(Value::as_f64).unwrap_or(1.0);
                        source.insert("every".into(), json!(every * SECONDS_PER_BEAT));
                    }
                }
            }
        }
        for child in map.values_mut() {
            settle_value(child);
        }
    } else if let Value::Array(items) = value {
        items.iter_mut().for_each(settle_value);
    }
}

/// Everything a show or bundle carries, settled; looks without an id get one.
pub fn settle_all(cues: &mut [Cue], presets: &mut [Preset], sequences: &mut [Sequence]) {
    for cue in cues {
        settle_spec(&mut cue.effect);
    }
    for preset in presets {
        preset.ensure_id();
        settle_spec(&mut preset.effect);
    }
    for sequence in sequences {
        settle_sequence(sequence);
    }
}

pub fn settle_sequence(sequence: &mut Sequence) {
    for step in &mut sequence.steps {
        step.settle();
        settle_spec(&mut step.cue.effect);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::Transition;
    use crate::sequence::{Ending, Step};

    #[test]
    fn a_step_counted_in_beats_lasts_as_long_as_it_did_at_120_bpm() {
        let old: Step = serde_json::from_value(json!({
            "name": "drop", "effect": { "effect": "solid" },
            "transition": { "type": "fade", "duration_seconds": 1.0 },
            "hold_seconds": null, "hold_beats": 16.0, "fade_beats": 2.0
        }))
        .unwrap();
        let mut sequence = Sequence::new("old", vec![old], Ending::Loop);
        settle_sequence(&mut sequence);
        let step = &sequence.steps[0];
        assert_eq!(step.hold(), Some(8.0));
        assert!(matches!(step.cue.transition, Transition::Fade { duration_seconds } if duration_seconds == 1.0));
        let saved = serde_json::to_value(step).unwrap();
        assert!(saved.get("hold_beats").is_none() && saved.get("fade_beats").is_none());
    }

    #[test]
    fn a_bounce_on_every_beat_gets_the_speed_that_made_it() {
        let mut spec = EffectSpec::new("bounce", json!({ "speed": 0.5, "sync": 1.0 }));
        settle_spec(&mut spec);
        assert!(spec.params.get("sync").is_none());
        // One sweep every half second: a round trip a second.
        assert_eq!(spec.params["speed"], json!(1.0));
    }

    #[test]
    fn modifiers_count_seconds_and_beat_looks_are_unwrapped() {
        let mut spec = EffectSpec::new(
            "beat",
            json!({ "every": 1, "look": { "effect": "modulate", "params": {
                "look": { "effect": "solid", "params": {} },
                "bindings": [{ "path": "/intensity", "source": { "type": "wave", "every": 8 } }]
            } } }),
        );
        settle_spec(&mut spec);
        assert_eq!(spec.effect, "modulate");
        assert_eq!(spec.params["bindings"][0]["source"]["every"], json!(4.0));
    }

    #[test]
    fn a_cue_look_settles_too() {
        let mut cue = Cue::new("c", EffectSpec::new("chase", json!({ "sync": 2.0 })), Transition::Cut);
        settle_spec(&mut cue.effect);
        assert_eq!(cue.effect.params["speed"], json!(1.0));
    }
}
