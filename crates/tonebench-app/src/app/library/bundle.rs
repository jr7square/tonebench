//! Presets packed together with the captures and impulse responses they use, to
//! be shared or moved to another computer.
//!
//! A `.tonebench` file is a ZIP archive with a `preset.toml`, whose file paths
//! all read `files/NAME`, and those files. Any archive program can open it. If the
//! player put captures in sections for pedals, `sections.toml` says which.
//!
//! Archives come from strangers. Names in them are only compared with each
//! other and never used as paths, sizes are counted while unpacking instead of
//! believed, and only captures and impulse responses are accepted.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use sha2::{Digest, Sha256};
use tempfile::NamedTempFile;
use tonebench_engine::{Preset, PresetBlock, PresetFile};
use zip::{ZipArchive, ZipWriter, result::ZipError, write::SimpleFileOptions};

use super::{
    super::{
        effects,
        files::{self, Added, LARGEST_PRESET, SaveError},
    },
    folder::{self, free_name, safe_name, stem},
    models::{captures_folder, stomp_at, stomp_folder},
    starter,
};
use crate::gear::Stomp;

/// Extension of packed presets.
pub const EXTENSION: &str = "tonebench";
const PRESET: &str = "preset.toml";
const FILES: &str = "files/";
const SECTIONS: &str = "sections.toml";
/// Largest capture or impulse response.
const LARGEST_FILE: u64 = 64 << 20;
/// Most that all of them may take.
const LARGEST_TOTAL: u64 = 512 << 20;

/// Files used by blocks, also those in lanes.
fn files_mut(blocks: &mut [PresetBlock]) -> Vec<&mut PresetFile> {
    let mut found = Vec::new();
    for block in blocks {
        found.extend(block.file.as_mut());
        found.extend(files_mut(&mut block.a));
        found.extend(files_mut(&mut block.b));
    }
    found
}

/// Adds the hashes that are not known yet, because the preset is saved before
/// its files have been loaded. Without them, nobody could tell later that a file
/// was changed.
pub fn note_contents(preset: &mut Preset) {
    for file in files_mut(&mut preset.blocks) {
        if file.sha256.is_none() {
            // It is reported as missing when it is to be played.
            file.sha256 = hash_of(&file.path).ok();
        }
    }
}

/// SHA-256 of a capture or impulse response in hexadecimal.
pub(super) fn hash_of(path: &Path) -> io::Result<String> {
    // Opening a pipe would wait for ever.
    if !fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a file"));
    }
    let mut total = 0;
    copy(
        Limited::new(fs::File::open(path)?, &mut total),
        &mut io::sink(),
    )
}

/// Writes a preset for use elsewhere: packed with its files, or alone if `path`
/// says so. Returns the names of files that are missing.
pub fn export(path: &Path, preset: &Preset, replace: bool) -> Result<Vec<String>, SaveError> {
    if !files::has_extension(path, EXTENSION) {
        let overwrite = if replace {
            files::Overwrite::Always
        } else {
            files::Overwrite::Never
        };
        return files::save(path, preset, &overwrite).map(|_| Vec::new());
    }
    if !replace && fs::exists(path)? {
        return Err(SaveError::WouldOverwrite);
    }
    let folder = path.parent().unwrap_or(Path::new("."));
    let mut out = NamedTempFile::new_in(folder)?;
    let missing = pack(&mut out, preset)?;
    out.as_file().sync_all()?;
    let result = if replace {
        out.persist(path)
    } else {
        out.persist_noclobber(path)
    };
    match result {
        Ok(_) => Ok(missing),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            Err(SaveError::WouldOverwrite)
        }
        Err(error) => Err(error.error.into()),
    }
}

fn pack(out: &mut (impl Write + io::Seek), preset: &Preset) -> Result<Vec<String>, SaveError> {
    let mut preset = preset.clone();
    let mut archive = ZipWriter::new(out);
    let options = SimpleFileOptions::default();
    let mut packed: HashMap<PathBuf, PresetFile> = HashMap::new();
    let mut names = Vec::new();
    let mut missing = Vec::new();
    let mut total = 0;
    let mut credits = false;
    let mut sections = BTreeMap::new();
    for file in files_mut(&mut preset.blocks) {
        if let Some(done) = packed.get(&file.path) {
            file.clone_from(done);
            continue;
        }
        let source = file.path.clone();
        let extension = source.extension().unwrap_or_default().to_string_lossy();
        let name = free_name(&safe_name(&stem(&source)), &names);
        names.push(name.clone());
        file.path = format!("{FILES}{name}.{}", extension.to_lowercase()).into();
        match fs::File::open(&source) {
            Ok(input) => {
                let input = Limited::new(input, &mut total);
                archive
                    .start_file(file.path.to_string_lossy(), options)
                    .map_err(io::Error::from)?;
                let hash = copy(input, &mut archive)?;
                credits |= starter::included(&hash).is_some();
                if let Some(stomp) = stomp_at(&source) {
                    let inside = file.path.to_string_lossy().into_owned();
                    sections.insert(inside, stomp_folder(stomp));
                }
                file.sha256 = Some(hash);
            }
            Err(error) if error.kind() == io::ErrorKind::NotFound => missing.push(name),
            Err(error) => return Err(error.into()),
        }
        packed.insert(source, file.clone());
    }
    if credits {
        archive
            .start_file(starter::CREDITS_NAME, options)
            .map_err(io::Error::from)?;
        archive.write_all(starter::CREDITS.as_bytes())?;
    }
    if let Some(text) = (!sections.is_empty())
        .then(|| toml::to_string(&sections).ok())
        .flatten()
    {
        archive
            .start_file(SECTIONS, options)
            .map_err(io::Error::from)?;
        archive.write_all(text.as_bytes())?;
    }
    let text = preset.to_toml()?;
    archive
        .start_file(PRESET, options)
        .map_err(io::Error::from)?;
    archive.write_all(text.as_bytes())?;
    archive.finish().map_err(io::Error::from)?;
    Ok(missing)
}

/// Copies a preset into the library in `root`, with the files packed with it.
/// It gets another name if its own is among those `taken`.
pub fn import(path: &Path, root: &Path, taken: &[String]) -> Result<Added, String> {
    if !files::has_extension(path, EXTENSION) {
        let (mut preset, _) = files::read(path)?;
        if preset.name.trim().is_empty() {
            preset.name = stem(path);
        }
        return folder::adopt(root, preset, taken);
    }
    let explain = |error| match error {
        ZipError::Io(error) => error.to_string(),
        _ => "not a packed preset, or damaged".to_owned(),
    };
    let archive = fs::File::open(path).map_err(|error| error.to_string())?;
    let mut archive = ZipArchive::new(io::BufReader::new(archive)).map_err(explain)?;
    let mut text = String::new();
    {
        let preset = archive.by_name(PRESET).map_err(|error| match error {
            ZipError::FileNotFound => "there is no preset in it".to_owned(),
            error => explain(error),
        })?;
        let mut total = 0;
        let mut preset = Limited {
            left: LARGEST_PRESET,
            ..Limited::new(preset, &mut total)
        };
        (preset.read_to_string(&mut text)).map_err(|error| error.to_string())?;
    }
    let mut preset = Preset::from_toml(&text).map_err(|error| files::reason(&error))?;
    if preset.name.trim().is_empty() {
        preset.name = stem(path);
    }

    let captures = captures_folder(root);
    fs::create_dir_all(&captures).map_err(|error| error.to_string())?;
    let sections = sections(&mut archive);
    let mut unpacked: HashMap<PathBuf, Unpacked> = HashMap::new();
    let mut total = 0;
    for file in files_mut(&mut preset.blocks) {
        if unpacked.contains_key(&file.path) {
            continue;
        }
        let inside = file.path.to_str().unwrap_or_default().to_owned();
        let name = inside.strip_prefix(FILES).filter(|name| {
            !name.contains(['/', '\\']) && effects::for_file(Path::new(name)).is_some()
        });
        let Some(name) = name.map(Path::new) else {
            return Err(format!("it uses a file it should not: {inside}"));
        };
        let extension = name.extension().unwrap_or_default().to_string_lossy();
        let name = (safe_name(&stem(name)), extension.to_lowercase());
        let new = match archive.by_name(&inside) {
            Ok(source) => {
                let mut to = NamedTempFile::new_in(&captures).map_err(|error| error.to_string())?;
                let hash = copy(Limited::new(source, &mut total), &mut to)
                    .and_then(|hash| to.as_file().sync_all().map(|()| hash))
                    .map_err(|error| format!("{}: {error}", name.0))?;
                let expected = file.sha256.as_ref();
                if expected.is_some_and(|expected| !expected.eq_ignore_ascii_case(&hash)) {
                    return Err(format!("{} is damaged", name.0));
                }
                Some((to, hash))
            }
            Err(ZipError::FileNotFound) => None,
            Err(error) => return Err(explain(error)),
        };
        unpacked.insert(file.path.clone(), Unpacked { name, new });
    }

    // Everything is in order, so the files can get their names.
    let mut created = Vec::new();
    let placed: io::Result<HashMap<PathBuf, PathBuf>> = unpacked
        .into_iter()
        .map(|(inside, file)| {
            let section = inside.to_str().and_then(|inside| sections.get(inside));
            let mut folder = captures.clone();
            if let Some(stomp) = section.filter(|_| files::has_extension(&inside, "nam")) {
                folder.push(stomp_folder(*stomp));
                fs::create_dir_all(&folder)?;
            }
            Ok((inside, file.place(&folder, &mut created)?))
        })
        .collect();
    let result = placed
        .map_err(|error| error.to_string())
        .and_then(|placed| {
            for file in files_mut(&mut preset.blocks) {
                if let Some(path) = placed.get(&file.path) {
                    file.path.clone_from(path);
                }
            }
            folder::adopt(root, preset, taken)
        });
    if result.is_err() {
        for path in created {
            let _ = fs::remove_file(path);
        }
    }
    result
}

/// The sections that captures in an archive belong in, by their paths. What is
/// strange or not known is left out: then a capture goes where it says it belongs.
fn sections(archive: &mut ZipArchive<impl Read + io::Seek>) -> HashMap<String, Stomp> {
    let mut text = String::new();
    let mut total = 0;
    let read = archive.by_name(SECTIONS).ok().and_then(|file| {
        let mut file = Limited {
            left: LARGEST_PRESET,
            ..Limited::new(file, &mut total)
        };
        file.read_to_string(&mut text).ok()
    });
    let table: HashMap<String, toml::Value> = read
        .and_then(|_| toml::from_str(&text).ok())
        .unwrap_or_default();
    let known = table.into_iter().filter_map(|(path, name)| {
        let mut stomps = Stomp::ALL.into_iter();
        let stomp = stomps.find(|stomp| name.as_str() == Some(stomp_folder(*stomp)))?;
        Some((path, stomp))
    });
    known.collect()
}

/// A file that is about to go among the captures.
pub(super) struct Unpacked {
    /// Safe name and extension.
    pub name: (String, String),
    /// Its contents and their hash, unless they were left out.
    pub new: Option<(NamedTempFile, String)>,
}

impl Unpacked {
    /// Gives the file a name in `folder` unless the same one is already there.
    pub fn place(self, folder: &Path, created: &mut Vec<PathBuf>) -> io::Result<PathBuf> {
        let (name, extension) = self.name;
        let mut path = folder.join(format!("{name}.{extension}"));
        let Some((mut file, hash)) = self.new else {
            return Ok(path);
        };
        for number in 2_u32.. {
            match file.persist_noclobber(&path) {
                Ok(_) => {
                    created.push(path.clone());
                    return Ok(path);
                }
                Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                    let there = fs::File::open(&path)?;
                    if copy(there, &mut io::sink())? == hash {
                        return Ok(path);
                    }
                    file = error.file;
                    path = folder.join(format!("{name} {number}.{extension}"));
                }
                Err(error) => return Err(error.error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }
}

/// Copies everything and returns its SHA-256 in hexadecimal.
pub(super) fn copy(mut from: impl Read, to: &mut impl Write) -> io::Result<String> {
    let mut hash = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        let count = from.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hash.update(&buffer[..count]);
        to.write_all(&buffer[..count])?;
    }
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Refuses to read more than a file, or all of them together, may hold.
pub(super) struct Limited<'a, R> {
    from: R,
    left: u64,
    total: &'a mut u64,
}

impl<'a, R> Limited<'a, R> {
    pub fn new(from: R, total: &'a mut u64) -> Self {
        Self {
            from,
            left: LARGEST_FILE,
            total,
        }
    }
}

impl<R: Read> Read for Limited<'_, R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let count = self.from.read(buffer)?;
        *self.total += count as u64;
        match self.left.checked_sub(count as u64) {
            Some(left) if *self.total <= LARGEST_TOTAL => self.left = left,
            _ => return Err(io::Error::other("too large")),
        }
        Ok(count)
    }
}
