use serde::{Deserialize, Serialize};

use crate::effect_spec::EffectSpec;

/// How the engine moves from the previous cue's output to this one's (docs section 23).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Transition {
    Cut,
    Fade { duration_seconds: f64 },
}

/// One step of a show: a scene (currently a single effect) plus how to get there (docs section 22).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cue {
    pub name: String,
    pub effect: EffectSpec,
    pub transition: Transition,
}

impl Cue {
    pub fn new(name: impl Into<String>, effect: EffectSpec, transition: Transition) -> Self {
        Self { name: name.into(), effect, transition }
    }
}
