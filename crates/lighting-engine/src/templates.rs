use serde_json::json;

use crate::cue::{Cue, Transition};
use crate::effect_spec::EffectSpec;

/// The standard tournament cue templates (docs section 66), wired to concrete
/// effects. Templates stay editable — this is just a sensible starting show.
pub fn tournament_cues() -> Vec<Cue> {
    vec![
        Cue::new(
            "WAITING",
            EffectSpec::new("solid", json!({ "color": { "r": 0, "g": 30, "b": 70, "w": 0 } })),
            Transition::Cut,
        ),
        Cue::new(
            "COUNTDOWN",
            EffectSpec::new("pulse", json!({ "color": { "r": 255, "g": 30, "b": 0, "w": 0 }, "speed": 1.5 })),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "MATCH_START",
            EffectSpec::new(
                "wave",
                json!({ "color": { "r": 0, "g": 80, "b": 255, "w": 20 }, "speed": 1.4, "width": 0.15, "tail": 0.35, "intensity": 1.0 }),
            ),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "GAMEPLAY",
            EffectSpec::new("fire", json!({ "height": 0.75, "turbulence": 0.6, "speed": 2.5 })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
        Cue::new(
            "ROUND_WIN",
            EffectSpec::new("flash", json!({ "color": { "r": 255, "g": 210, "b": 60, "w": 60 }, "duration": 0.4 })),
            Transition::Cut,
        ),
        Cue::new(
            "ROUND_LOSS",
            EffectSpec::new("solid", json!({ "color": { "r": 60, "g": 0, "b": 0, "w": 0 } })),
            Transition::Fade { duration_seconds: 0.5 },
        ),
        Cue::new(
            "MATCH_WIN",
            EffectSpec::new("sparkle", json!({ "color": { "r": 255, "g": 215, "b": 90, "w": 60 }, "density": 0.25 })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
        Cue::new(
            "BREAK",
            EffectSpec::new("solid", json!({ "color": { "r": 40, "g": 35, "b": 25, "w": 20 } })),
            Transition::Fade { duration_seconds: 1.0 },
        ),
    ]
}
