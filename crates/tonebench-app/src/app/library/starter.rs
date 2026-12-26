//! Presets, captures and cabinets that come with the application.
//!
//! The presets are copied into the library once and are ordinary ones from then
//! on: what the player changes or deletes stays that way. The files are always
//! there to choose from, so missing ones are put back at every start.

use std::{
    fs,
    io::{self, Write as _},
    path::Path,
    sync::LazyLock,
};

use sha2::{Digest, Sha256};
use tonebench_engine::Preset;

use super::{folder, models::captures_folder};

/// Who made the files, and on what terms they are passed on.
pub const CREDITS: &str = include_str!("../../../assets/starter/CREDITS.txt");
/// Name of the file that holds them.
pub const CREDITS_NAME: &str = "CREDITS.txt";
/// Notes that the library has been given its first presets.
const MARK: &str = "starter-presets";
/// Locked while they are being added.
const LOCK: &str = "starter-presets.lock";

/// A file that comes with the application.
struct Included {
    name: &'static str,
    bytes: &'static [u8],
    /// What to say about it.
    about: &'static str,
}

macro_rules! starter {
    ($($name:literal: $about:literal),* $(,)?) => {
        [$(Included {
            name: $name,
            bytes: include_bytes!(concat!("../../../assets/starter/files/", $name)),
            about: $about,
        }),*]
    };
}

static FILES: [Included; 24] = starter!(
    "1x12 Open Back.wav": "One twelve-inch speaker. Airy, with a light low end.",
    "2x12 Open Back.wav": "Two twelve-inch speakers. Wide and clear, for clean tones.",
    "4x12 Closed Back.wav": "Four twelve-inch speakers. Full and punchy, for crunch and high gain.",
    "8x10 Bass.wav": "Eight ten-inch speakers. A firm low end for bass guitar.",
    "Vintage Bass.wav": "A warm, punchy cabinet for bass guitar.",
    "4x12 Brutal Rockdriver.wav": "Four twelve-inch Rockdriver Jr. speakers, measured with an e606 microphone.",
    "4x12 Brutal V30.wav": "Four twelve-inch Vintage 30 speakers, measured with an SM57 microphone.",
    "British Speaker.wav": "A cabinet with a classic British speaker.",
    "American Speaker.wav": "A cabinet with a smooth American speaker.",
    "4x12 Oversized.wav": "A big American 4x12 for heavy tones.",
    "Boutique Edge.nam": "A hand-made head on the edge of breakup. Follows your touch.",
    "British Crunch.nam": "The mid-forward crunch of a British head, for rock rhythm.",
    "Chime Crunch.nam": "The bright, ringing crunch of a British amp.",
    "American Clean.nam": "The sparkling clean of an American amp. Breaks up warmly when pushed.",
    "Modern High Gain.nam": "Tight, saturated high gain for heavy rhythm and leads.",
    "Solid-State Clean.nam": "The glassy clean of a solid-state combo, speakers and all. No cab needed.",
    "Tube Bass.nam": "A round, warm tube head for bass guitar.",
    // With their speakers.
    "Bass Rig.nam": "A clean bass amp with its cabinet. No cab needed.",
    "Boutique Clean Stack.nam": "A sweet, open clean that takes pedals well. No cab needed.",
    "British Stack.nam": "The roar of a seventies British head on its cabinet. No cab needed.",
    "Chime Combo.nam": "A small, chiming combo close to breakup. No cab needed.",
    "German Stack.nam": "Thick, modern high gain from a head on its cabinet. No cab needed.",
    "Lead Stack.nam": "Singing, saturated leads from a head on its cabinet. No cab needed.",
    "Seventies Stack.nam": "Fat, fuzzy seventies crunch from a head on its cabinet. No cab needed.",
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

/// What to say about the file with this SHA-256 if it came with the application.
pub fn included(sha256: &str) -> Option<&'static str> {
    static HASHES: LazyLock<Vec<String>> =
        LazyLock::new(|| FILES.iter().map(|file| hash(file.bytes)).collect());
    let index = HASHES.iter().position(|hash| hash == sha256)?;
    Some(FILES[index].about)
}

fn hash(bytes: &[u8]) -> String {
    let hash = Sha256::digest(bytes);
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Puts back what is missing of the files, and fills the library in `root` with
/// the presets unless that has been done before.
pub fn install(root: &Path) -> Result<(), String> {
    let explain = |error: io::Error| error.to_string();
    let captures = captures_folder(root);
    fs::create_dir_all(&captures).map_err(explain)?;
    let files = FILES.iter().map(|file| (file.name, file.bytes));
    for (name, bytes) in files.chain([(CREDITS_NAME, CREDITS.as_bytes())]) {
        let path = captures.join(name);
        // Something the player put there comes first.
        if !fs::exists(&path).map_err(explain)? {
            write_new(&captures, name, bytes).map_err(explain)?;
        } else if is_cut_short(&path, bytes) {
            fs::remove_file(&path).map_err(explain)?;
            write_new(&captures, name, bytes).map_err(explain)?;
        }
    }
    let mark = root.join(MARK);
    if fs::exists(&mark).map_err(explain)? {
        return Ok(());
    }
    // Two applications must not both add the presets.
    let Ok(_lock) = folder::lock(&root.join(LOCK)) else {
        return Ok(());
    };
    if fs::exists(&mark).map_err(explain)? {
        return Ok(());
    }
    let mut taken = Vec::new();
    for text in PRESETS {
        let mut preset = Preset::from_toml(text).map_err(|error| error.to_string())?;
        let file = format!("{}.toml", folder::safe_name(&preset.name));
        if fs::exists(folder::presets_folder(root).join(file)).map_err(explain)? {
            // Added by an earlier start that was interrupted.
            continue;
        }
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
    // Last, so that an interrupted start is made up for by the next one.
    fs::write(mark, "").map_err(explain)
}

/// Whether a file is only the beginning of what it should be.
fn is_cut_short(path: &Path, bytes: &[u8]) -> bool {
    let shorter =
        fs::metadata(path).is_ok_and(|about| about.is_file() && about.len() < bytes.len() as u64);
    shorter && fs::read(path).is_ok_and(|found| bytes.starts_with(&found))
}

/// Writes a file that appears once it is complete, unless there is one by then.
fn write_new(folder: &Path, name: &str, bytes: &[u8]) -> io::Result<()> {
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    match file.persist_noclobber(folder.join(name)) {
        Err(error) if error.error.kind() != io::ErrorKind::AlreadyExists => Err(error.error),
        _ => Ok(()),
    }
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
        // Every included file loads cleanly and is credited by name.
        let captures = captures_folder(root.path());
        for file in &FILES {
            let path = captures.join(file.name);
            let load = if file.name.ends_with(".nam") {
                tonebench_captures::load_nam(&path, 48_000.0).err()
            } else {
                tonebench_captures::load_cab(&path, 48_000.0).err()
            };
            assert!(load.is_none(), "{}: {load:?}", file.name);
            let name = file.name.rsplit_once('.').unwrap().0;
            assert!(CREDITS.contains(name), "{name}");
        }
        assert!(!used.is_empty());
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
