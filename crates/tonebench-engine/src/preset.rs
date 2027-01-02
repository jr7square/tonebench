//! Saved chains.
//!
//! Presets are TOML files. Older versions can be read, and are brought to the
//! present format; captures are stored relative to the preset.

use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs, io,
    path::{Component, Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{MAX_DEPTH, MidiBinding, SPLIT};

/// How many snapshots (scenes) a preset can hold.
pub const SNAPSHOT_COUNT: usize = 4;

/// Written format. Version 3 had no snapshots or MIDI bindings, version 2 had no mono blocks,
/// and version 1 no lanes, tempo and notes either.
const VERSION: u32 = 4;
const OLDEST_VERSION: u32 = 1;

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
    #[error("preset version {0} is not supported (expected {OLDEST_VERSION} to {VERSION})")]
    Version(u32),
    /// Something other than a split has blocks in lanes.
    #[error("effect `{0}` cannot have lanes `a` and `b`; only `{split}` can", split = SPLIT.id)]
    Lanes(String),
    /// Splits are nested deeper than [`MAX_DEPTH`].
    #[error("splits are nested more than {MAX_DEPTH} deep")]
    TooDeep,
    /// More snapshots than [`SNAPSHOT_COUNT`].
    #[error("a preset holds at most {SNAPSHOT_COUNT} snapshots")]
    TooManySnapshots,
    /// The preset file could not be read or written.
    #[error("cannot access {}: {reason}", path.display())]
    Io {
        /// The preset file.
        path: PathBuf,
        /// What went wrong.
        reason: String,
    },
}

/// A saved chain, stored as TOML.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    version: u32,
    /// Display name.
    pub name: String,
    /// Beats per minute, for synced times.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<f32>,
    /// Index of the active snapshot (`0..SNAPSHOT_COUNT`), when snapshots are present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub active_snapshot: Option<usize>,
    /// Saved snapshots within this preset, recalling bypass states and knob settings
    /// without replacing the chain.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub snapshots: Vec<PresetSnapshot>,
    /// Blocks from input to output.
    #[serde(default)]
    pub blocks: Vec<PresetBlock>,
}

/// One saved snapshot (scene) inside a [`Preset`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetSnapshot {
    /// Slot index (`0..SNAPSHOT_COUNT`). If omitted, uses the list position.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot: Option<usize>,
    /// Display name, or empty for the slot number.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Beats per minute in this snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tempo: Option<f32>,
    /// State of each block in pre-order chain traversal order.
    #[serde(default)]
    pub blocks: Vec<PresetBlockState>,
}

/// Saved bypass, knob values, and note lengths for one block in a [`PresetSnapshot`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetBlockState {
    /// Whether the block is switched off.
    #[serde(default)]
    pub bypassed: bool,
    /// Values by parameter identifier. Missing ones keep the block's value.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f32>,
    /// Note lengths by parameter identifier, for parameters that follow the tempo.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
}

/// The part of a preset that every version has.
#[derive(Deserialize)]
struct Format {
    version: u32,
}

/// One block of a [`Preset`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetBlock {
    /// Effect identifier.
    pub effect: String,
    /// Whether the block is switched off.
    #[serde(default)]
    pub bypassed: bool,
    /// Whether left and right stay apart, instead of being joined into one.
    #[serde(default)]
    pub stereo: bool,
    /// The capture or impulse response it uses.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<PresetFile>,
    /// Values by parameter identifier. Missing ones use defaults.
    #[serde(default)]
    pub params: BTreeMap<String, f32>,
    /// Note lengths by parameter identifier, for parameters that follow the
    /// tempo, such as `1/8.`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
    /// MIDI message that toggles or switches this block's bypass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi_bypass: Option<MidiBinding>,
    /// Blocks in lane A, if this is a split.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub a: Vec<PresetBlock>,
    /// Blocks in lane B, if this is a split.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub b: Vec<PresetBlock>,
}

/// Reference to a file used by a block.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PresetFile {
    /// Where the file is. [`Preset::write`] stores it relative to the preset
    /// where possible and [`Preset::read`] makes it absolute again.
    pub path: PathBuf,
    /// SHA-256 of the contents in hexadecimal, to notice changes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
}

impl Preset {
    /// Creates a preset in the current format.
    #[must_use]
    pub fn new(name: &str, blocks: Vec<PresetBlock>) -> Self {
        Self {
            version: VERSION,
            name: name.to_owned(),
            tempo: None,
            active_snapshot: None,
            snapshots: Vec::new(),
            blocks,
        }
    }

    /// Reads a preset.
    pub fn from_toml(text: &str) -> Result<Self, PresetError> {
        // Looked at first, because other versions have other fields.
        let Format { version } = toml::from_str(text)?;
        if !(OLDEST_VERSION..=VERSION).contains(&version) {
            return Err(PresetError::Version(version));
        }
        let mut preset: Self = toml::from_str(text)?;
        preset.check()?;
        preset.upgrade();
        Ok(preset)
    }

    /// Gives a preset from an earlier version the form of this one, sounding the same.
    /// [`Preset::from_toml`] has done it already.
    pub fn upgrade(&mut self) {
        if self.version < 3 {
            keep_stereo(&mut self.blocks);
        }
        give_rates(&mut self.blocks);
        self.version = VERSION;
    }

    /// Checks that lanes and snapshots are valid.
    pub(crate) fn check(&self) -> Result<(), PresetError> {
        if self.snapshots.len() > SNAPSHOT_COUNT {
            return Err(PresetError::TooManySnapshots);
        }
        fn check(blocks: &[PresetBlock], depth: usize) -> Result<(), PresetError> {
            for block in blocks {
                if block.effect == SPLIT.id {
                    if depth == MAX_DEPTH {
                        return Err(PresetError::TooDeep);
                    }
                    check(&block.a, depth + 1)?;
                    check(&block.b, depth + 1)?;
                } else if !block.a.is_empty() || !block.b.is_empty() {
                    return Err(PresetError::Lanes(block.effect.clone()));
                }
            }
            Ok(())
        }
        check(&self.blocks, 0)
    }

    /// Writes a preset.
    pub fn to_toml(&self) -> Result<String, PresetError> {
        Ok(toml::to_string_pretty(self)?)
    }

    /// Reads a preset file.
    pub fn read(path: &Path) -> Result<Self, PresetError> {
        let access = |error| access_error(path, &error);
        let mut preset = Self::from_toml(&fs::read_to_string(path).map_err(access)?)?;
        let folder = folder_of(path).map_err(access)?;
        each_file(&mut preset.blocks, &mut |file| {
            file.path = simplify(&folder.join(&file.path));
        });
        Ok(preset)
    }

    /// Writes a preset file. An existing one is replaced only once the new
    /// contents are complete.
    pub fn write(&self, path: &Path) -> Result<(), PresetError> {
        let access = |error| access_error(path, &error);
        let folder = folder_of(path).map_err(access)?;
        let mut preset = self.clone();
        each_file(&mut preset.blocks, &mut |file| {
            if let Some(relative) = relative_to(&file.path, &folder) {
                file.path = relative;
            }
        });
        let text = preset.to_toml()?;
        let mut name = OsString::from(".");
        name.push(path.file_name().unwrap_or_default());
        name.push(format!(".{}.tmp", std::process::id()));
        let temporary = folder.join(name);
        let written = fs::write(&temporary, text).and_then(|()| fs::rename(&temporary, path));
        written.map_err(|error| {
            let _ = fs::remove_file(&temporary);
            access(error)
        })
    }
}

/// Makes blocks sound as they did when all of them were stereo. Captures had a
/// switch for it among their parameters.
fn keep_stereo(blocks: &mut [PresetBlock]) {
    for block in blocks {
        let switch = (block.effect == "nam").then(|| block.params.remove("stereo"));
        block.stereo = switch.flatten().is_none_or(|on| on >= 0.5);
        keep_stereo(&mut block.a);
        keep_stereo(&mut block.b);
    }
}

/// The rotary speaker had a switch between two speeds before it had a rate.
fn give_rates(blocks: &mut [PresetBlock]) {
    const SPEEDS: [f32; 2] = [0.8, 6.7];
    for block in blocks {
        if block.effect == "rotary"
            && let Some(fast) = block.params.remove("fast")
        {
            let [slow, quick] = SPEEDS;
            let rate = slow + (quick - slow) * fast.clamp(0.0, 1.0);
            block.params.entry("rate".to_owned()).or_insert(rate);
        }
        give_rates(&mut block.a);
        give_rates(&mut block.b);
    }
}

fn each_file(blocks: &mut [PresetBlock], change: &mut impl FnMut(&mut PresetFile)) {
    for block in blocks {
        if let Some(file) = &mut block.file {
            change(file);
        }
        each_file(&mut block.a, change);
        each_file(&mut block.b, change);
    }
}

fn access_error(path: &Path, error: &io::Error) -> PresetError {
    PresetError::Io {
        path: path.to_owned(),
        reason: error.to_string(),
    }
}

fn folder_of(path: &Path) -> io::Result<PathBuf> {
    let mut folder = std::path::absolute(path)?;
    folder.pop();
    Ok(folder)
}

/// Removes `x/..` steps, unless symbolic links make that a different file.
fn simplify(path: &Path) -> PathBuf {
    let mut simple = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                simple.pop();
            }
            Component::CurDir => {}
            part => simple.push(part),
        }
    }
    if same_file(&simple, path) {
        simple
    } else {
        path.to_owned()
    }
}

/// The way from `folder` to `path`, with forward slashes so that it works on
/// every system. `None` if they share only a root, or if symbolic links make
/// the relative path lead elsewhere.
fn relative_to(path: &Path, folder: &Path) -> Option<PathBuf> {
    let shared = (path.components())
        .zip(folder.components())
        .take_while(|(a, b)| a == b)
        .map(|(part, _)| part);
    let common = shared.clone().count();
    if !shared
        .into_iter()
        .any(|p| matches!(p, Component::Normal(_)))
    {
        return None;
    }
    let up = folder.components().skip(common).map(|_| "..");
    let down = path.components().skip(common);
    let parts: Option<Vec<&str>> = up
        .map(Some)
        .chain(down.map(|part| part.as_os_str().to_str()))
        .collect();
    let relative = PathBuf::from(parts?.join("/"));
    same_file(&folder.join(&relative), path).then_some(relative)
}

/// Whether two spellings lead to the same place. Missing files cannot be
/// checked and count as the same.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        (Err(_), Err(_)) => true,
        _ => false,
    }
}
