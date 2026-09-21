use serde::{Deserialize, Serialize};

/// "When OBS switches to this scene, play that sequence."
///
/// Bindings are only needed when the names differ: an unbound scene still
/// finds a sequence — then a cue — of the same name, so naming a sequence
/// after the OBS scene is enough to wire the two together.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SceneBinding {
    pub scene: String,
    pub sequence: String,
}

impl SceneBinding {
    pub fn new(scene: impl Into<String>, sequence: impl Into<String>) -> Self {
        Self { scene: scene.into(), sequence: sequence.into() }
    }

    pub fn matches(&self, scene: &str) -> bool {
        self.scene.eq_ignore_ascii_case(scene.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_binding_matches_its_scene_whatever_the_case() {
        let binding = SceneBinding::new("Intro Tournoi", "Opening");
        assert!(binding.matches("intro tournoi"));
        assert!(binding.matches("  Intro Tournoi "), "OBS scene names can carry stray spaces");
        assert!(!binding.matches("Intro"));
    }
}
