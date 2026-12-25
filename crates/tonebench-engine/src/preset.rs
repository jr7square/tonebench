use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

const VERSION: u32 = 1;

/// Why a preset could not be read or written.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PresetError {
    /// The text is not a valid preset.
    #[error("invalid preset: {0}")]
    Parse(#[from] toml::de::Error),
    /// The preset could not be written as TOML.
    #[error("cannot write preset: {0}")]
    Write(#[from] toml::ser::Error),
    /// The preset comes from a different format version.
    #[error("preset version {0} is not supported (expected {VERSION})")]
    Version(u32),
}

/// A saved chain, stored as TOML.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    version: u32,
    /// Display name.
    pub name: String,
    /// Blocks from input to output.
    #[serde(default)]
    pub blocks: Vec<PresetBlock>,
}

/// One block of a [`Preset`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetBlock {
    /// Effect identifier.
    pub effect: String,
    /// Whether the block is switched off.
    #[serde(default)]
    pub bypassed: bool,
    /// Values by parameter identifier. Missing ones use defaults.
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
}

impl Preset {
    /// Creates a preset in the current format.
    #[must_use]
    pub fn new(name: &str, blocks: Vec<PresetBlock>) -> Self {
        Self {
            version: VERSION,
            name: name.to_owned(),
            blocks,
        }
    }

    /// Reads a preset.
    pub fn from_toml(text: &str) -> Result<Self, PresetError> {
        let preset: Self = toml::from_str(text)?;
        if preset.version == VERSION {
            Ok(preset)
        } else {
            Err(PresetError::Version(preset.version))
        }
    }

    /// Writes a preset.
    pub fn to_toml(&self) -> Result<String, PresetError> {
        Ok(toml::to_string_pretty(self)?)
    }
}
