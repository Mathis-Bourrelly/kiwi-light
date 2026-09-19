use lighting_core::{Patch, Project, ProjectError, Rig};

use crate::cue::Cue;
use crate::preset::Preset;

/// Packs cues and presets into a `lighting_core::Project`'s generic `cues`/
/// `effects` fields (docs section 34: the project format stores them as plain
/// JSON so future engine versions can read shows saved by older ones).
pub fn project_for(
    name: impl Into<String>,
    patch: Patch,
    rig: Rig,
    cues: &[Cue],
    presets: &[Preset],
) -> Result<Project, serde_json::Error> {
    let mut project = Project::new(name, patch);
    project.rig = Some(rig);
    project.cues = cues.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
    project.effects = presets.iter().map(serde_json::to_value).collect::<Result<_, _>>()?;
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

/// Loads a show file, decoding its cues/presets and falling back to the
/// patch's default layout if no custom bar positions were saved.
pub fn load_show(path: impl AsRef<std::path::Path>) -> Result<(Patch, Rig, Vec<Cue>, Vec<Preset>), ShowError> {
    let project = Project::load(path).map_err(ShowError::Project)?;
    let cues = cues_from_project(&project).map_err(ShowError::Json)?;
    let presets = presets_from_project(&project).map_err(ShowError::Json)?;
    let rig = project.rig.clone().unwrap_or_else(|| Rig::uniform(project.patch.bars, project.patch.pixels_per_bar));
    Ok((project.patch, rig, cues, presets))
}

/// Saves patch + bar layout + cues + presets as a show file, overwriting any previous save (docs section 36).
pub fn save_show(
    path: impl AsRef<std::path::Path>,
    name: impl Into<String>,
    patch: Patch,
    rig: Rig,
    cues: &[Cue],
    presets: &[Preset],
) -> Result<(), ShowError> {
    let project = project_for(name, patch, rig, cues, presets).map_err(ShowError::Json)?;
    project.save(path).map_err(ShowError::Project)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::Transition;
    use crate::effect_spec::EffectSpec;
    use lighting_core::{ColorOrder, PixelDirection, PixelFormat};
    use serde_json::json;

    fn sample_patch() -> Patch {
        Patch { bars: 10, pixels_per_bar: 60, pixel_format: PixelFormat::Rgbw, color_order: ColorOrder::Rgbw, pixel_direction: PixelDirection::Forward }
    }

    #[test]
    fn saves_and_loads_cues_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");

        let cues = vec![Cue::new("waiting", EffectSpec::new("solid", json!({ "color": { "r": 0, "g": 0, "b": 255, "w": 0 } })), Transition::Cut)];
        let rig = Rig::uniform(sample_patch().bars, sample_patch().pixels_per_bar);
        save_show(&path, "Test Show", sample_patch(), rig, &cues, &[]).unwrap();

        let (patch, loaded_rig, loaded_cues, loaded_presets) = load_show(&path).unwrap();
        assert_eq!(patch, sample_patch());
        assert_eq!(loaded_rig.bars.len(), 10);
        assert_eq!(loaded_cues.len(), 1);
        assert_eq!(loaded_cues[0].name, "waiting");
        assert!(loaded_presets.is_empty());
    }

    #[test]
    fn custom_bar_positions_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");

        let mut rig = Rig::uniform(sample_patch().bars, sample_patch().pixels_per_bar);
        rig.set_bar_transform(0, 3.5, -2.0, 0.0);
        save_show(&path, "Test Show", sample_patch(), rig, &[], &[]).unwrap();

        let (_, loaded_rig, _, _) = load_show(&path).unwrap();
        assert_eq!(loaded_rig.bars[0].x, 3.5);
        assert_eq!(loaded_rig.bars[0].z, -2.0);
    }

    #[test]
    fn saves_and_loads_presets_roundtrip() {
        use crate::preset::Preset;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("show.lighting");

        let presets = vec![Preset::new("Blue Wave", EffectSpec::new("wave", json!({ "speed": 0.6 })))];
        let rig = Rig::uniform(sample_patch().bars, sample_patch().pixels_per_bar);
        save_show(&path, "Test Show", sample_patch(), rig, &[], &presets).unwrap();

        let (_, _, _, loaded_presets) = load_show(&path).unwrap();
        assert_eq!(loaded_presets.len(), 1);
        assert_eq!(loaded_presets[0].name, "Blue Wave");
        assert_eq!(loaded_presets[0].effect.effect, "wave");
    }
}
