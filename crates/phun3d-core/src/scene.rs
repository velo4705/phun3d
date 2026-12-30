//! `.phun3d` JSON scene file format: save, load and share.
//!
//! Files are human-readable JSON with a small versioned envelope around the
//! serialized [`World`]. Bare world JSON (without the envelope) is also
//! accepted for convenience.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::world::World;

/// Current scene file format version.
pub const FORMAT_VERSION: u32 = 1;
/// Format identifier written into every file.
pub const FORMAT_ID: &str = "phun3d.scene";

/// Versioned scene envelope.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SceneFile {
    pub format: String,
    pub format_version: u32,
    pub name: String,
    pub world: World,
}

impl SceneFile {
    pub fn from_world(name: impl Into<String>, world: World) -> Self {
        Self {
            format: FORMAT_ID.to_string(),
            format_version: FORMAT_VERSION,
            name: name.into(),
            world,
        }
    }

    /// Serialize to pretty JSON.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Write to a `.phun3d` file.
    pub fn save(&self, path: impl AsRef<Path>) -> std::io::Result<()> {
        let json = self
            .to_json()
            .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e))?;
        std::fs::write(path, json)
    }

    /// Parse an envelope or a bare serialized world.
    pub fn from_json(json: &str) -> Result<World, SceneLoadError> {
        // First try the versioned envelope.
        if let Ok(mut file) = serde_json::from_str::<SceneFile>(json) {
            file.world.rebuild_after_load();
            return Ok(file.world);
        }
        // Fall back to a bare world.
        let mut world: World = serde_json::from_str(json)?;
        world.rebuild_after_load();
        Ok(world)
    }

    /// Read and parse a scene file.
    pub fn load(path: impl AsRef<Path>) -> Result<World, SceneLoadError> {
        let json = std::fs::read_to_string(path)?;
        Self::from_json(&json)
    }

    /// Save a world under a scene name.
    pub fn save_world(
        world: &World,
        name: impl Into<String>,
        path: impl AsRef<Path>,
    ) -> Result<(), SceneLoadError> {
        // Serialize a clone so the on-disk world owns its data cleanly.
        let file = SceneFile::from_world(name, world.clone());
        file.save(path)?;
        Ok(())
    }
}

/// Errors returned when loading a scene.
#[derive(Debug)]
pub enum SceneLoadError {
    Io(std::io::Error),
    Json(serde_json::Error),
}

impl std::fmt::Display for SceneLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SceneLoadError::Io(e) => write!(f, "I/O error: {e}"),
            SceneLoadError::Json(e) => write!(f, "JSON error: {e}"),
        }
    }
}

impl std::error::Error for SceneLoadError {}

impl From<std::io::Error> for SceneLoadError {
    fn from(e: std::io::Error) -> Self {
        SceneLoadError::Io(e)
    }
}

impl From<serde_json::Error> for SceneLoadError {
    fn from(e: serde_json::Error) -> Self {
        SceneLoadError::Json(e)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math::Vec3;
    use crate::shape::ShapeKind;

    #[test]
    fn world_json_roundtrip() {
        let mut w = World::default();
        w.spawn(ShapeKind::Sphere { radius: 0.5 }, Vec3::new(1.0, 2.0, 3.0));
        w.spawn_static(
            ShapeKind::Plane {
                normal: Vec3::y(),
            },
            Vec3::zeros(),
            [0.3; 4],
        );
        let json = SceneFile::from_world("test", w.clone()).to_json().unwrap();
        let loaded = SceneFile::from_json(&json).unwrap();
        assert_eq!(loaded.bodies.len(), 2);
        assert!(loaded.bodies[0].collider.is_some());
        assert_eq!(loaded.step_count, 0);
    }
}
