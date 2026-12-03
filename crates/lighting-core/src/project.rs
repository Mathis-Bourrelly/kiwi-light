use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::patch::Patch;
use crate::rig::Rig;

/// Current schema version this build of the engine understands (docs section 35, 114).
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum ProjectError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("project schema {found} is newer than supported schema {supported}")]
    UnsupportedSchema { found: u32, supported: u32 },
}

/// A saved show (docs section 34, 113). Effects/scenes/cues are kept as opaque JSON
/// for now since the effect engine (Phase 2) doesn't exist yet.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub patch: Patch,
    /// Custom bar positions, if the user moved any (docs section 59). `None`
    /// means "derive the layout from `patch` via `Rig::uniform`".
    #[serde(default)]
    pub rig: Option<Rig>,
    #[serde(default)]
    pub groups: Vec<String>,
    #[serde(default)]
    pub effects: Vec<serde_json::Value>,
    #[serde(default)]
    pub scenes: Vec<serde_json::Value>,
    #[serde(default)]
    pub cues: Vec<serde_json::Value>,
    /// What fires a show off from outside — OBS scene bindings today. Added
    /// after the fact, hence `default`: shows saved before it exist and load
    /// with none, and builds that predate it ignore the field.
    #[serde(default)]
    pub triggers: Vec<serde_json::Value>,
}

impl Project {
    pub fn new(name: impl Into<String>, patch: Patch) -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            name: name.into(),
            patch,
            rig: None,
            groups: Vec::new(),
            effects: Vec::new(),
            scenes: Vec::new(),
            cues: Vec::new(),
            triggers: Vec::new(),
        }
    }

    pub fn save(&self, path: impl AsRef<Path>) -> Result<(), ProjectError> {
        let json = serde_json::to_string_pretty(self)?;
        fs::write(path, json)?;
        Ok(())
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, ProjectError> {
        let raw = fs::read_to_string(path)?;
        let project: Project = serde_json::from_str(&raw)?;
        if project.schema_version > CURRENT_SCHEMA_VERSION {
            return Err(ProjectError::UnsupportedSchema {
                found: project.schema_version,
                supported: CURRENT_SCHEMA_VERSION,
            });
        }
        Ok(project)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::patch::{ColorOrder, PixelDirection, PixelFormat};

    fn sample_patch() -> Patch {
        Patch {
            bars: 10,
            pixels_per_bar: 60,
            pixel_format: PixelFormat::Rgbw,
            color_order: ColorOrder::Rgbw,
            pixel_direction: PixelDirection::Forward,
            first_universe: 1,
            calibration: Default::default(),
        }
    }

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("tournament.lighting");

        let project = Project::new("Tournament Arena", sample_patch());
        project.save(&path).unwrap();

        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded.name, "Tournament Arena");
        assert_eq!(loaded.schema_version, CURRENT_SCHEMA_VERSION);
        assert_eq!(loaded.patch, sample_patch());
    }

    #[test]
    fn rejects_newer_schema_version() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("future.lighting");

        let mut project = Project::new("Future Project", sample_patch());
        project.schema_version = CURRENT_SCHEMA_VERSION + 1;
        project.save(&path).unwrap();

        let err = Project::load(&path).unwrap_err();
        assert!(matches!(err, ProjectError::UnsupportedSchema { .. }));
    }
}
