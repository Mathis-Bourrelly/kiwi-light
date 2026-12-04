use serde::{Deserialize, Serialize};

use crate::effect_spec::EffectSpec;

/// How the engine moves from the previous cue's output to this one's (docs section 23).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Transition {
    Cut,
    Fade { duration_seconds: f64 },
}

/// A button of the show: it plays a look or a sequence, coming in on its
/// transition. It fires when pressed, on its key, or when OBS switches to its
/// scene (docs section 22).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cue {
    pub name: String,
    /// Its own look, played when it links to nothing.
    pub effect: EffectSpec,
    pub transition: Transition,
    /// The library look it plays, by id: editing that look changes the cue.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<String>,
    /// The sequence it plays from the top, by name. Wins over a look.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<String>,
    /// The keyboard key that fires it, as the browser names it ("KeyA", "Digit1").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// The OBS scene that fires it, when its name is not the cue's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene: Option<String>,
}

impl Cue {
    pub fn new(name: impl Into<String>, effect: EffectSpec, transition: Transition) -> Self {
        Self { name: name.into(), effect, transition, look: None, sequence: None, key: None, scene: None }
    }

    /// Whether OBS switching to this scene fires it: its scene, or failing
    /// that its own name.
    pub fn answers_scene(&self, scene: &str) -> bool {
        let scene = scene.trim();
        match &self.scene {
            Some(own) => own.trim().eq_ignore_ascii_case(scene),
            None => self.name.eq_ignore_ascii_case(scene),
        }
    }
}
