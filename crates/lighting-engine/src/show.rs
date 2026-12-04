use lighting_core::{Patch, Project, ProjectError, Rig};

use crate::cue::Cue;
use crate::preset::Preset;
use crate::sequence::Sequence;
use crate::trigger::SceneBinding;

/// Everything a saved show holds. Grouped into one value rather than passed
/// around as a widening list of arguments, so adding to a show (sequences,
/// scene bindings) does not ripple through every call site.
#[derive(Debug, Clone)]
pub struct Show {
    pub patch: Patch,
    pub rig: Rig,
    pub cues: Vec<Cue>,
    pub presets: Vec<Preset>,
    pub sequences: Vec<Sequence>,
    pub bindings: Vec<SceneBinding>,
}

/// Packs a show into a `lighting_core::Project`'s generic fields (docs section
/// 34: the project format stores them as plain JSON so future engine versions
/// can read shows saved by older ones).
///
/// Sequences go in `scenes`, a field the format always had and nothing used
/// until now, and the scene bindings in `triggers`, which is new and optional.
/// Neither costs a schema bump: an older build reading a newer show simply
/// ignores what it does not know, and a newer build reading an older one finds
/// the fields empty.
pub fn project_for(name: impl Into<String>, show: &Show) -> Result<Project, serde_json::Error> {
    let mut project = Project::new(name, show.patch.clone());
    project.rig = Some(show.rig.clone());
    project.cues = show.cues.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    project.effects = show.presets.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    project.scenes = show.sequences.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    project.triggers = show.bindings.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    Ok(project)
}

/// Recovers the typed cue list from a loaded project.
pub fn cues_from_project(project: &Project) -> Result<Vec<Cue>, serde_json::Error> {
    project.cues.iter().cloned().map(serde_json::from_value).collect()
}

/// Recovers the typed preset list from a loaded project.
pub fn presets_from_project(project: &Project) -> Result<Vec<Preset>, serde_json::Error> {
    project.effects.iter().cloned().map(serde_json::from_value).collect()
}

/// Recovers the typed sequences from a loaded project.
pub fn sequences_from_project(project: &Project) -> Result<Vec<Sequence>, serde_json::Error> {
    project.scenes.iter().cloned().map(serde_json::from_value).collect()
}

/// Recovers the typed scene bindings from a loaded project.
pub fn bindings_from_project(project: &Project) -> Result<Vec<SceneBinding>, serde_json::Error> {
    project.triggers.iter().cloned().map(serde_json::from_value).collect()
}

#[derive(Debug)]
pub enum ShowError {
    Project(ProjectError),
    Json(serde_json::Error),
}

impl std::fmt::Display for ShowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShowError::Project(e) => write!(f, "{e}"),
            ShowError::Json(e) => write!(f, "{e}"),
        }
    }
}

/// Loads a show file, decoding everything in it and falling back to the
/// patch's default layout if no custom bar positions were saved.
pub fn load_show(path: impl AsRef<std::path::Path>) -> Result<Show, ShowError> {
    let project = Project::load(path).map_err(ShowError::Project)?;
    let mut cues = cues_from_project(&project).map_err(ShowError::Json)?;
    let mut presets = presets_from_project(&project).map_err(ShowError::Json)?;
    let mut sequences = sequences_from_project(&project).map_err(ShowError::Json)?;
    crate::settle::settle_all(&mut cues, &mut presets, &mut sequences);
    let bindings = bindings_from_project(&project).map_err(ShowError::Json)?;
    let rig = project.rig.clone().unwrap_or_else(|| Rig::uniform(project.patch.bars, project.patch.pixels_per_bar));
    Ok(Show { patch: project.patch, rig, cues, presets, sequences, bindings })
}

/// Saves the whole show, overwriting any previous save (docs section 36).
pub fn save_show(path: impl AsRef<std::path::Path>, name: impl Into<String>, show: &Show) -> Result<(), ShowError> {
    let project = project_for(name, show).map_err(ShowError::Json)?;
    project.save(path).map_err(ShowError::Project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::Transition;
    use crate::effect_spec::EffectSpec;
    use crate::sequence::{Ending, Step};
    use lighting_core::{ColorOrder, PixelDirection, PixelFormat};
    use serde_json::json;

    fn sample_patch() -> Patch {
        Patch { bars: 10, pixels_per_bar: 60, pixel_format: PixelFormat::Rgbw, color_order: ColorOrder::Rgbw, pixel_direction: PixelDirection::Forward, first_universe: 1, calibration: Default::default() }
    }

    fn empty_show() -> Show {
        Show {
            patch: sample_patch(),
            rig: Rig::uniform(sample_patch().bars, sample_patch().pixels_per_bar),
            cues: Vec::new(),
            presets: Vec::new(),
            sequences: Vec::new(),
            bindings: Vec::new(),
        }
    }

    fn save_and_load(show: &Show) -> Show {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");
        save_show(&path, "Test Show", show).unwrap();
        load_show(&path).unwrap()
    }

    #[test]
    fn saves_and_loads_cues_roundtrip() {
        let mut show = empty_show();
        show.cues = vec![Cue::new(
            "waiting",
            EffectSpec::new("solid", json!({ "color": { "r": 0, "g": 0, "b": 255, "w": 0 } })),
            Transition::Cut,
        )];

        let loaded = save_and_load(&show);
        assert_eq!(loaded.patch, sample_patch());
        assert_eq!(loaded.rig.bars.len(), 10);
        assert_eq!(loaded.cues.len(), 1);
        assert_eq!(loaded.cues[0].name, "waiting");
        assert!(loaded.presets.is_empty());
    }

    #[test]
    fn custom_bar_positions_roundtrip() {
        let mut show = empty_show();
        show.rig.set_bar_transform(0, 3.5, 1.0, -2.0, 0.0);

        let loaded = save_and_load(&show);
        assert_eq!(loaded.rig.bars[0].x, 3.5);
        assert_eq!(loaded.rig.bars[0].y, 1.0);
        assert_eq!(loaded.rig.bars[0].z, -2.0);
    }

    #[test]
    fn saves_and_loads_presets_roundtrip() {
        let mut show = empty_show();
        show.presets = vec![Preset::new("Blue Wave", EffectSpec::new("wave", json!({ "speed": 0.6 })))];

        let loaded = save_and_load(&show);
        assert_eq!(loaded.presets.len(), 1);
        assert_eq!(loaded.presets[0].name, "Blue Wave");
        assert_eq!(loaded.presets[0].effect.effect, "wave");
    }

    #[test]
    fn saves_and_loads_sequences_roundtrip() {
        let mut show = empty_show();
        show.sequences = vec![Sequence::new(
            "Opening",
            vec![
                Step::new(
                    Cue::new("sweep", EffectSpec::new("wipe", json!({ "speed": 0.8 })), Transition::Fade { duration_seconds: 1.5 }),
                    Some(4.0),
                ),
                Step::new(Cue::new("hold", EffectSpec::new("fire", json!({})), Transition::Cut), None),
            ],
            Ending::GoToCue { name: "idle".into() },
        )];

        let loaded = save_and_load(&show);
        assert_eq!(loaded.sequences.len(), 1);
        let sequence = &loaded.sequences[0];
        assert_eq!(sequence.name, "Opening");
        assert_eq!(sequence.steps.len(), 2);
        assert_eq!(sequence.steps[0].hold(), Some(4.0));
        assert_eq!(sequence.steps[0].cue.effect.effect, "wipe");
        assert!(matches!(sequence.steps[0].cue.transition, Transition::Fade { duration_seconds } if duration_seconds == 1.5));
        assert_eq!(sequence.steps[1].hold(), None);
        assert_eq!(sequence.ending, Ending::GoToCue { name: "idle".into() });
    }

    #[test]
    fn saves_and_loads_scene_bindings_roundtrip() {
        let mut show = empty_show();
        show.bindings = vec![SceneBinding::new("Intro Tournoi", "Opening")];

        let loaded = save_and_load(&show);
        assert_eq!(loaded.bindings, vec![SceneBinding::new("Intro Tournoi", "Opening")]);
    }

    #[test]
    fn a_show_saved_before_sequences_existed_still_loads() {
        // Exactly what an older build wrote: no `scenes`, no `triggers`.
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");
        let legacy = json!({
            "schema_version": 1,
            "name": "Old Show",
            "patch": serde_json::to_value(sample_patch()).unwrap(),
            "cues": [{ "name": "waiting", "effect": { "effect": "solid", "params": {} }, "transition": { "type": "cut" } }],
        });
        std::fs::write(&path, serde_json::to_string(&legacy).unwrap()).unwrap();

        let loaded = load_show(&path).unwrap();
        assert_eq!(loaded.cues.len(), 1);
        assert!(loaded.sequences.is_empty());
        assert!(loaded.bindings.is_empty());
        assert_eq!(loaded.rig.bars.len(), 10, "a missing rig still falls back to the patch layout");
    }
}
