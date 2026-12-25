//! Presets, captures and cabinets that come with the application.
//!
//! They are copied into the library once and are ordinary presets from then
//! on: what the player changes or deletes stays that way.

use std::{
    fs,
    io::{self, Write as _},
    path::Path,
};

use sha2::{Digest, Sha256};
use tonebench_engine::Preset;

use super::folder;

/// Who made the files, and on what terms they are passed on.
pub const CREDITS: &str = include_str!("../../../assets/starter/CREDITS.txt");
/// Name of the file that holds them.
pub const CREDITS_NAME: &str = "CREDITS.txt";
/// Notes that the library has been given its first presets.
const MARK: &str = "starter-presets";

macro_rules! starter {
    ($($name:literal),* $(,)?) => {
        [$(($name, include_bytes!(concat!("../../../assets/starter/files/", $name)))),*]
    };
}

static FILES: [(&str, &[u8]); 10] = starter!(
    "1x12 Open Back.wav",
    "2x12 Open Back.wav",
    "4x12 Closed Back.wav",
    "8x10 Bass.wav",
    "Boutique Edge.nam",
    "British Crunch.nam",
    "Chime Crunch.nam",
    "Modern High Gain.nam",
    "Solid-State Clean.nam",
    "Tube Bass.nam",
);

/// Their paths start with `files/`.
static PRESETS: [&str; 6] = [
    include_str!("../../../assets/starter/British Crunch.toml"),
    include_str!("../../../assets/starter/Chime Crunch.toml"),
    include_str!("../../../assets/starter/Clean Chorus.toml"),
    include_str!("../../../assets/starter/Edge of Breakup.toml"),
    include_str!("../../../assets/starter/Modern High Gain.toml"),
    include_str!("../../../assets/starter/Tube Bass.toml"),
];

/// Whether a file with this SHA-256 came with the application.
pub fn is_included(sha256: &str) -> bool {
    FILES.iter().any(|(_, bytes)| hash(bytes) == sha256)
}

fn hash(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Fills the library in `root` unless that has been done before.
pub fn install(root: &Path) -> Result<(), String> {
    let explain = |error: io::Error| error.to_string();
    fs::create_dir_all(root).map_err(explain)?;
    // Taken before anything else, so that two applications do not both do it.
    match fs::File::create_new(root.join(MARK)) {
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => return Ok(()),
        result => result.map_err(explain)?,
    };
    let captures = root.join("captures");
    fs::create_dir_all(&captures).map_err(explain)?;
    let credits = (CREDITS_NAME, CREDITS.as_bytes());
    for (name, bytes) in FILES.into_iter().chain([credits]) {
        // Something the player put there comes first.
        match fs::File::create_new(captures.join(name)) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            file => file
                .and_then(|mut file| file.write_all(bytes))
                .map_err(explain)?,
        }
    }
    let mut taken = Vec::new();
    for text in PRESETS {
        let mut preset = Preset::from_toml(text).map_err(|error| error.to_string())?;
        for file in &mut preset
            .blocks
            .iter_mut()
            .filter_map(|block| block.file.as_mut())
        {
            let name = file.path.file_name().unwrap_or_default().to_owned();
            file.path = captures.join(name);
        }
        let added = folder::adopt(root, preset, &taken)?;
        taken.push(added.preset.name);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use tonebench_engine::Preset;

    use super::{
        super::{super::files, bundle},
        *,
    };

    fn installed(root: &Path) -> Vec<Preset> {
        let presets = fs::read_dir(folder::presets_folder(root)).unwrap();
        presets
            .map(|file| files::read(&file.unwrap().path()).unwrap().0)
            .collect()
    }

    #[test]
    fn every_preset_loads_and_every_file_is_used() {
        let root = tempfile::tempdir().unwrap();
        install(root.path()).unwrap();
        let presets = installed(root.path());
        assert_eq!(presets.len(), PRESETS.len());
        let mut used = HashSet::new();
        for preset in presets {
            for block in preset.blocks {
                let effect = tonebench_dsp::find_effect(&block.effect);
                for id in block.params.keys() {
                    assert!(effect.is_none_or(|e| e.params.iter().any(|p| p.id == id)));
                }
                if let Some(file) = block.file {
                    let load = match block.effect.as_str() {
                        "nam" => tonebench_captures::load_nam(&file.path, 48_000.0).err(),
                        _ => tonebench_captures::load_cab(&file.path, 48_000.0).err(),
                    };
                    assert!(load.is_none(), "{}: {load:?}", file.path.display());
                    used.insert(file.path.file_name().unwrap().to_owned());
                } else {
                    assert!(effect.is_some(), "{}", block.effect);
                }
            }
        }
        assert_eq!(used.len(), FILES.len());
        // Everything is credited by the name it has here.
        for (name, _) in FILES {
            let name = name.rsplit_once('.').unwrap().0;
            assert!(CREDITS.contains(name), "{name}");
        }
    }

    #[test]
    fn deleted_presets_do_not_come_back() {
        let root = tempfile::tempdir().unwrap();
        install(root.path()).unwrap();
        fs::remove_dir_all(folder::presets_folder(root.path())).unwrap();
        install(root.path()).unwrap();
        assert!(!folder::presets_folder(root.path()).exists());
    }

    #[test]
    fn exported_presets_carry_the_credits() {
        let root = tempfile::tempdir().unwrap();
        install(root.path()).unwrap();
        let preset = installed(root.path()).remove(0);
        for (preset, credited) in [(preset, true), (Preset::new("Own", Vec::new()), false)] {
            let path = root.path().join(format!("{}.tonebench", preset.name));
            bundle::export(&path, &preset, false).unwrap();
            let archive = fs::File::open(&path).unwrap();
            let mut archive = zip::ZipArchive::new(archive).unwrap();
            assert_eq!(archive.by_name(CREDITS_NAME).is_ok(), credited);
            bundle::import(&path, root.path(), &[]).unwrap();
        }
    }
}
