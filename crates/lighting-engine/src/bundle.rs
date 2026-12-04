use std::path::Path;

use lighting_core::Project;
use serde::{Deserialize, Serialize};

use crate::cue::Cue;
use crate::preset::Preset;
use crate::sequence::Sequence;
use crate::show::{cues_from_project, presets_from_project, sequences_from_project, ShowError};

/// Marks a file as ours, so importing something else says so instead of
/// silently landing an empty bundle.
pub const BUNDLE_KIND: &str = "kiwi-light-bundle";
pub const BUNDLE_VERSION: u32 = 1;

/// A few cues, presets or sequences on their own, outside any show.
///
/// A show file is the whole rig — patch, bar positions, everything — and
/// opening one replaces what is on the console. A bundle is the other thing an
/// operator needs: taking the three looks they built at home to the machine at
/// the venue, without touching that machine's patch or losing what is already
/// on it. So it carries *only* the portable parts, and importing one always
/// adds rather than replaces.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Bundle {
    pub kind: String,
    pub version: u32,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub cues: Vec<Cue>,
    #[serde(default)]
    pub presets: Vec<Preset>,
    #[serde(default)]
    pub sequences: Vec<Sequence>,
}

impl Bundle {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            kind: BUNDLE_KIND.to_string(),
            version: BUNDLE_VERSION,
            name: name.into(),
            cues: Vec::new(),
            presets: Vec::new(),
            sequences: Vec::new(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.cues.is_empty() && self.presets.is_empty() && self.sequences.is_empty()
    }
}

/// Writes a bundle as indented JSON.
///
/// Indented because these files are meant to be sent to someone, and a file a
/// person can open and read is one they can check before importing it.
pub fn write_bundle(path: impl AsRef<Path>, bundle: &Bundle) -> Result<(), ShowError> {
    let text = serde_json::to_string_pretty(bundle).map_err(ShowError::Json)?;
    std::fs::write(path, text).map_err(|e| ShowError::Project(lighting_core::ProjectError::Io(e)))
}

/// Reads a bundle, or a whole show file read as one.
///
/// Both are offered because an operator handed a `.lighting` show will try to
/// import it, and refusing on the grounds that it is the wrong kind of file
/// would be pedantic: a show holds cues, presets and sequences too, and taking
/// those out of it is exactly what they meant.
pub fn read_bundle(path: impl AsRef<Path>) -> Result<Bundle, ShowError> {
    let text = std::fs::read_to_string(path).map_err(|e| ShowError::Project(lighting_core::ProjectError::Io(e)))?;
    let value: serde_json::Value = serde_json::from_str(&text).map_err(ShowError::Json)?;

    let mut bundle = if value.get("kind").and_then(serde_json::Value::as_str) == Some(BUNDLE_KIND) {
        serde_json::from_value(value).map_err(ShowError::Json)?
    } else {
        let project: Project = serde_json::from_value(value).map_err(ShowError::Json)?;
        Bundle {
            kind: BUNDLE_KIND.to_string(),
            version: BUNDLE_VERSION,
            name: project.name.clone(),
            cues: cues_from_project(&project).map_err(ShowError::Json)?,
            presets: presets_from_project(&project).map_err(ShowError::Json)?,
            sequences: sequences_from_project(&project).map_err(ShowError::Json)?,
        }
    };
    crate::settle::settle_all(&mut bundle.cues, &mut bundle.presets, &mut bundle.sequences);
    Ok(bundle)
}

/// A name that is not taken yet: `Opening`, then `Opening (2)`, `Opening (3)`.
///
/// Imported items are never allowed to quietly overwrite something of the same
/// name. A cue list with two `Opening`s is a mess an operator can see and fix
/// in a second; a cue silently replaced by a stranger's version is one they
/// find out about during the show.
pub fn unique_name(taken: &[String], wanted: &str) -> String {
    if !taken.iter().any(|name| name == wanted) {
        return wanted.to_string();
    }
    for suffix in 2..1000 {
        let candidate = format!("{wanted} ({suffix})");
        if !taken.iter().any(|name| *name == candidate) {
            return candidate;
        }
    }
    wanted.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cue::Transition;
    use crate::effect_spec::EffectSpec;
    use crate::sequence::{Ending, Step};
    use crate::show::{save_show, Show};
    use lighting_core::{ColorOrder, Patch, PixelDirection, PixelFormat, Rig};
    use serde_json::json;

    fn cue(name: &str) -> Cue {
        Cue::new(name, EffectSpec::new("solid", json!({})), Transition::Cut)
    }

    fn sample() -> Bundle {
        let mut bundle = Bundle::new("Selection");
        bundle.cues = vec![cue("Opening")];
        bundle.presets = vec![Preset::new("Blue Wave", EffectSpec::new("wave", json!({ "speed": 0.6 })))];
        bundle.sequences =
            vec![Sequence::new("Intro", vec![Step::new(cue("Opening"), Some(2.0))], Ending::Loop)];
        bundle
    }

    #[test]
    fn a_bundle_survives_the_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("looks.kiwilooks");
        write_bundle(&path, &sample()).unwrap();

        let loaded = read_bundle(&path).unwrap();
        assert_eq!(loaded.kind, BUNDLE_KIND);
        assert_eq!(loaded.name, "Selection");
        assert_eq!(loaded.cues.len(), 1);
        assert_eq!(loaded.cues[0].name, "Opening");
        assert_eq!(loaded.presets[0].effect.effect, "wave");
        assert_eq!(loaded.sequences[0].steps.len(), 1);
    }

    #[test]
    fn a_whole_show_file_imports_as_a_bundle_of_its_parts() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("venue.lighting");
        let patch = Patch {
            bars: 4,
            pixels_per_bar: 30,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        };
        let show = Show {
            rig: Rig::uniform(patch.bars, patch.pixels_per_bar),
            patch,
            cues: vec![cue("Waiting")],
            presets: vec![Preset::new("Warm", EffectSpec::new("solid", json!({})))],
            sequences: Vec::new(),
            bindings: Vec::new(),
        };
        save_show(&path, "Venue", &show).unwrap();

        let bundle = read_bundle(&path).unwrap();
        assert_eq!(bundle.name, "Venue");
        assert_eq!(bundle.cues.len(), 1);
        assert_eq!(bundle.presets.len(), 1);
    }

    #[test]
    fn something_that_is_not_ours_is_reported_rather_than_imported_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("notes.json");
        std::fs::write(&path, r#"{"hello":"world"}"#).unwrap();
        assert!(read_bundle(&path).is_err());
    }

    #[test]
    fn a_name_already_taken_gets_a_number() {
        let taken = vec!["Opening".to_string(), "Opening (2)".to_string()];
        assert_eq!(unique_name(&taken, "Closing"), "Closing");
        assert_eq!(unique_name(&taken, "Opening"), "Opening (3)");
    }
}
