use serde::{Deserialize, Serialize};

use crate::effect_spec::EffectSpec;

/// A named, reusable effect configuration (docs section 65): unlike a cue, a
/// preset carries no transition — it's just "this effect with these params,
/// saved under a name" so it can be reused across many cues.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Preset {
    pub name: String,
    pub effect: EffectSpec,
}

impl Preset {
    pub fn new(name: impl Into<String>, effect: EffectSpec) -> Self {
        Self { name: name.into(), effect }
    }
}
