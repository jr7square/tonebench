//! The preset library on disk.
//!
//! Inside the application's folder there are
//! - `presets`: one file per preset, which the player may also manage with
//!   other programs, and in it `deleted`, from where nothing is ever removed;
//! - `captures`: amps and cabinets, see [`super::models`];
//! - `drafts`: unsaved edits. `live-N.toml` follows the chain being edited, and
//!   is held by the running application that has locked `live-N.lock`. If a live
//!   draft has no holder, its session ended unexpectedly.

use std::{
    collections::HashMap,
    ffi::OsStr,
    fs, io,
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use serde::{Deserialize, Serialize};
use tonebench_engine::Preset;

use super::super::files::{self, Added, Prepared, SaveError, has_extension};

/// Unsaved edits kept before the oldest are dropped.
const MOST_DRAFTS: usize = 50;
/// Applications that can run at once and still recover from a crash.
const MOST_SLOTS: usize = 16;
/// Longest file name made from a preset name, in bytes. File systems allow 255,
/// of which some is left for numbers.
const LONGEST_NAME: usize = 120;

/// What came of reading a preset: itself and its text, or what is wrong.
pub type Contents = Result<(Preset, String), String>;

/// A preset in the library.
#[derive(Debug)]
pub struct Entry {
    /// Its file.
    pub path: PathBuf,
    /// Display name.
    pub name: String,
    /// What is in it.
    pub contents: Contents,
}

impl Entry {
    /// Name of its file, which identifies it in the set list.
    #[must_use]
    pub fn file_name(&self) -> String {
        file_name(&self.path)
    }
}

/// Unsaved edits.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    /// The preset file they were made to, if it had been saved.
    pub source: Option<PathBuf>,
    /// What that file held then.
    pub text: Option<String>,
    /// The chain with the edits.
    pub preset: Preset,
}

/// A draft in the library.
#[derive(Clone, Debug)]
pub struct Kept {
    /// When it was kept, in milliseconds since 1970. No two are the same.
    pub id: u64,
    /// The edits, or why they cannot be read.
    pub draft: Result<Arc<Draft>, String>,
}

/// Everything in the library.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    /// Presets by name.
    pub presets: Vec<Arc<Entry>>,
    /// Unsaved edits, latest first.
    pub drafts: Vec<Arc<Kept>>,
    /// Deleted presets, latest first.
    pub deleted: Vec<Arc<Entry>>,
    /// Why the presets cannot be listed.
    pub problem: Option<String>,
}

impl Listing {
    fn is_same(&self, other: &Self) -> bool {
        fn same<T>(a: &[Arc<T>], b: &[Arc<T>]) -> bool {
            a.len() == b.len() && a.iter().zip(b).all(|(a, b)| Arc::ptr_eq(a, b))
        }
        same(&self.presets, &other.presets)
            && same(&self.drafts, &other.drafts)
            && same(&self.deleted, &other.deleted)
            && self.problem == other.problem
    }
}

/// Tells whether a file has changed without reading it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Stamp(Option<SystemTime>, u64);

impl Stamp {
    fn of(path: &Path) -> Self {
        let about = fs::metadata(path).ok();
        Self(
            about.as_ref().and_then(|about| about.modified().ok()),
            about.map_or(0, |about| about.len()),
        )
    }
}

/// Files that have been read before, so that only changed ones are read again.
pub(super) type Known<T> = HashMap<PathBuf, (Stamp, Arc<T>)>;

/// The library's folder.
pub struct Folder {
    root: PathBuf,
    presets: Known<Entry>,
    deleted: Known<Entry>,
    drafts: Known<Kept>,
    last: Option<Listing>,
    slot: Option<Slot>,
}

/// This application's place for its live draft.
struct Slot {
    live: PathBuf,
    /// Locked for as long as the application runs.
    _lock: Option<fs::File>,
}

impl Folder {
    /// Uses the library in `root`, the folder of the application.
    #[must_use]
    pub fn open(root: PathBuf) -> Self {
        Self {
            root,
            presets: HashMap::new(),
            deleted: HashMap::new(),
            drafts: HashMap::new(),
            last: None,
            slot: None,
        }
    }

    fn presets_folder(&self) -> PathBuf {
        presets_folder(&self.root)
    }

    fn deleted_folder(&self) -> PathBuf {
        self.presets_folder().join("deleted")
    }

    fn drafts_folder(&self) -> PathBuf {
        self.root.join("drafts")
    }

    /// Looks what there is. Returns nothing if that is the same as last time.
    pub fn look(&mut self) -> Option<Listing> {
        let mut listing = Listing::default();
        match look_in(&self.presets_folder(), &mut self.presets, is_toml, |path| {
            Some(read_entry(path))
        }) {
            Ok(presets) => listing.presets = presets,
            Err(error) => listing.problem = Some(error.to_string()),
        }
        let deleted = look_in(&self.deleted_folder(), &mut self.deleted, is_toml, |path| {
            let mut entry = read_entry(path);
            if entry.contents.is_err() {
                entry.name = stem(&original_name(path));
            }
            Some(entry)
        });
        listing.deleted = deleted.unwrap_or_default();
        let drafts = look_in(&self.drafts_folder(), &mut self.drafts, is_toml, read_kept);
        listing.drafts = drafts.unwrap_or_default();
        listing
            .presets
            .sort_by_cached_key(|entry| (entry.name.to_lowercase(), entry.path.clone()));
        // Their names start with the time.
        (listing.deleted).sort_by(|a, b| b.path.cmp(&a.path));
        listing
            .drafts
            .sort_by_key(|kept| std::cmp::Reverse(kept.id));
        if (self.last.as_ref()).is_some_and(|last| last.is_same(&listing)) {
            return None;
        }
        self.last = Some(listing.clone());
        Some(listing)
    }

    /// Saves a preset under a new file name.
    pub fn add(&self, preset: &Preset) -> Result<(PathBuf, String), SaveError> {
        add(&self.presets_folder(), preset)
    }

    /// Changes the name of a preset, and of its file.
    pub fn rename(&self, path: &Path, name: &str) -> Result<(PathBuf, String), SaveError> {
        let (mut preset, text) = files::read(path).map_err(io::Error::other)?;
        name.clone_into(&mut preset.name);
        let new_stem = safe_name(name);
        if stem(path).to_lowercase() == new_stem.to_lowercase() {
            let overwrite = files::Overwrite::IfUnchanged(text);
            let text = files::save(path, &preset, &overwrite)?;
            return Ok((path.to_owned(), text));
        }
        let (new, text) = self.add(&preset)?;
        if let Err(error) = fs::remove_file(path) {
            // Rather the old one than both.
            let _ = fs::remove_file(new);
            return Err(error.into());
        }
        Ok((new, text))
    }

    /// Copies a preset within the library.
    pub fn duplicate(&mut self, path: &Path) -> Result<Added, String> {
        let (preset, _) = files::read(path)?;
        let names = self.names();
        adopt(&self.root, preset, &names)
    }

    /// Display names of all presets.
    fn names(&mut self) -> Vec<String> {
        self.look();
        let presets = self.last.iter().flat_map(|listing| &listing.presets);
        presets.map(|entry| entry.name.clone()).collect()
    }

    /// Moves a preset to the deleted ones, unread and unchanged. Returns where
    /// it is.
    pub fn delete(&self, path: &Path) -> io::Result<PathBuf> {
        let to = self.place_among_deleted(path)?;
        move_file(path, &to)?;
        Ok(to)
    }

    /// Copies a preset to the deleted ones because it is about to be replaced.
    pub fn keep_replaced(&self, path: &Path) -> io::Result<()> {
        if path.parent() == Some(&self.presets_folder()) && path.exists() {
            fs::copy(path, self.place_among_deleted(path)?)?;
        }
        Ok(())
    }

    fn place_among_deleted(&self, path: &Path) -> io::Result<PathBuf> {
        place_among_deleted(&self.presets_folder(), path)
    }

    /// Puts a deleted preset back where it was, or next to what is there now.
    pub fn put_back(&self, path: &Path) -> io::Result<PathBuf> {
        put_back(&self.presets_folder(), path)
    }

    /// Keeps unsaved edits, in place of older ones if they continue those.
    pub fn keep(&self, id: u64, draft: &Draft, replaces: Option<u64>) -> Result<(), String> {
        write_draft(&self.draft_path(id), draft)?;
        // Dropping old ones can wait if it does not work now.
        if let Some(old) = replaces {
            let _ = self.forget(old);
        }
        let mut ids: Vec<_> = fs::read_dir(self.drafts_folder())
            .into_iter()
            .flatten()
            .filter_map(|file| draft_id(&file.ok()?.path()))
            .collect();
        ids.sort_unstable_by(|a, b| b.cmp(a));
        for id in ids.into_iter().skip(MOST_DRAFTS) {
            let _ = self.forget(id);
        }
        Ok(())
    }

    /// Drops unsaved edits.
    pub fn forget(&self, id: u64) -> io::Result<()> {
        remove_if_there(&self.draft_path(id))
    }

    fn draft_path(&self, id: u64) -> PathBuf {
        // Sorts by time in a file manager.
        self.drafts_folder().join(format!("{id:013}.toml"))
    }

    /// Records the chain as it is, to be found after a crash, or that there is
    /// nothing unsaved.
    pub fn guard(&mut self, draft: Option<&Draft>) -> Result<(), String> {
        let slot = self.slot.as_ref();
        match (draft, slot) {
            (None, None) => Ok(()),
            (None, Some(slot)) => remove_if_there(&slot.live).map_err(|error| error.to_string()),
            (Some(draft), Some(slot)) => write_draft(&slot.live, draft),
            (Some(_), None) => Err("too many copies of Tonebench are running".to_owned()),
        }
    }

    /// Keeps the copy of the chain that is there for after a crash, because the
    /// player closes the application although the edits cannot be kept. That
    /// takes no space, and an older copy is better than none.
    pub fn keep_live(&mut self, draft: &Draft) {
        // Newer if possible.
        let _ = self.guard(Some(draft));
        if let Some(slot) = &self.slot {
            self.adopt_live(&slot.live);
        }
    }

    /// Takes a slot, and keeps the edits of sessions that ended unexpectedly.
    /// Returns the latest of those.
    pub fn recover(&mut self) -> Option<u64> {
        let folder = self.drafts_folder();
        let mut latest = None;
        for number in 0..MOST_SLOTS {
            let live = folder.join(format!("live-{number}.toml"));
            if self.slot.is_some() && !live.exists() {
                continue;
            }
            let Ok(lock) = lock(&folder.join(format!("live-{number}.lock"))) else {
                continue;
            };
            if live.exists() {
                latest = latest.max(self.adopt_live(&live));
            }
            if self.slot.is_none() {
                self.slot = Some(Slot { live, _lock: lock });
            }
        }
        latest
    }

    fn adopt_live(&self, live: &Path) -> Option<u64> {
        let read = |path: &Path| read_kept(path).and_then(|kept| kept.draft.ok());
        let draft = read_draft(live).ok();
        let kept = fs::read_dir(self.drafts_folder()).ok()?;
        let already = kept
            .filter_map(|file| Some(file.ok()?.path()))
            .any(|path| draft.is_some() && read(&path).as_deref() == draft.as_ref());
        if already {
            // It ended between keeping the edits and moving on.
            let _ = fs::remove_file(live);
            return None;
        }
        let mut id = millis(fs::metadata(live).ok()?.modified().ok()?);
        while self.draft_path(id).exists() {
            id += 1;
        }
        // Also if it cannot be read: someone may still make sense of it.
        move_file(live, &self.draft_path(id)).ok()?;
        draft.map(|_| id)
    }
}

/// Where presets are in the application's folder.
#[must_use]
pub fn presets_folder(root: &Path) -> PathBuf {
    root.join("presets")
}

/// A free place in `deleted` in a folder, for a file with this name.
pub(super) fn place_among_deleted(folder: &Path, path: &Path) -> io::Result<PathBuf> {
    let folder = folder.join("deleted");
    fs::create_dir_all(&folder)?;
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    let mut time = now();
    loop {
        let mut stamped = std::ffi::OsString::from(format!("{time} "));
        stamped.push(name);
        let to = folder.join(stamped);
        if !fs::exists(&to)? {
            return Ok(to);
        }
        time += 1;
    }
}

/// Moves a deleted file back to a folder, or next to what has its name now.
pub(super) fn put_back(folder: &Path, path: &Path) -> io::Result<PathBuf> {
    let name = original_name(path);
    fs::create_dir_all(folder)?;
    let mut to = folder.join(&name);
    let mut number = 1;
    loop {
        match move_file(path, &to) {
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                number += 1;
                let extension = name.extension().unwrap_or_default().to_string_lossy();
                to = folder.join(format!("{} {number}.{extension}", stem(&name)));
            }
            result => return result.map(|()| to),
        }
    }
}

/// Saves a preset under a file name that is like its own and not taken.
fn add(folder: &Path, preset: &Preset) -> Result<(PathBuf, String), SaveError> {
    let mut new = Prepared::new(folder, preset)?;
    let name = safe_name(&preset.name);
    // Names that differ only in case would collide on other systems.
    let taken: Vec<String> = fs::read_dir(folder)?
        .filter_map(|file| Some(file.ok()?.file_name().to_string_lossy().to_lowercase()))
        .collect();
    for number in 1_u32.. {
        let file = match number {
            1 => format!("{name}.toml"),
            _ => format!("{name} {number}.toml"),
        };
        if taken.contains(&file.to_lowercase()) {
            continue;
        }
        let path = folder.join(file);
        match new.name(&path)? {
            Ok(text) => return Ok((path, text)),
            Err(again) => new = again,
        }
    }
    Err(SaveError::WouldOverwrite)
}

/// Adds a preset that must not be mistaken for one with the same name.
pub fn adopt(root: &Path, mut preset: Preset, taken: &[String]) -> Result<Added, String> {
    preset.name = free_name(
        &display_name(&preset.name).unwrap_or("Preset".into()),
        taken,
    );
    let (path, text) = add(&presets_folder(root), &preset).map_err(|error| match error {
        SaveError::Preset(error) => files::reason(&error),
        error => error.to_string(),
    })?;
    Ok(Added { path, preset, text })
}

/// `name`, or the first of "name 2", "name 3" and so on that is not taken.
/// Upper and lower case count as the same.
#[must_use]
pub fn free_name(name: &str, taken: &[String]) -> String {
    let is_taken = |name: &str| {
        let name = name.to_lowercase();
        taken.iter().any(|other| other.to_lowercase() == name)
    };
    if !is_taken(name) {
        return name.to_owned();
    }
    // "Lead 2" becomes "Lead 3", but "Route 66" does not become "Route 67".
    let base = name
        .rsplit_once(' ')
        .filter(|(base, number)| number.parse::<u32>().is_ok() && is_taken(base))
        .map_or(name, |(base, _)| base);
    let names = (2_u32..).map(|number| format!("{base} {number}"));
    let mut free = names.filter(|name| !is_taken(name));
    free.next().unwrap_or_default()
}

/// A name fit for one line, or nothing if there is nothing to see.
#[must_use]
pub fn display_name(name: &str) -> Option<String> {
    let visible = name.replace(char::is_control, " ");
    let name = visible.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// Makes a file name, without extension, that every system accepts and that
/// stays in its folder.
#[must_use]
pub fn safe_name(name: &str) -> String {
    let allowed = |c: char| {
        if c.is_control() || r#"/\:*?"<>|"#.contains(c) {
            '-'
        } else {
            c
        }
    };
    let name: String = name.chars().map(allowed).collect();
    // Windows drops dots and spaces at the end, and dots at the start hide files.
    let edges = |c: char| c == '.' || c.is_whitespace();
    let mut name = name.trim_matches(edges);
    if name.len() > LONGEST_NAME {
        name = name[..name.floor_char_boundary(LONGEST_NAME)].trim_end_matches(edges);
    }
    // Devices on Windows, whatever follows the first dot.
    let device = name.split('.').next().unwrap_or_default().trim_end();
    let device = device.to_uppercase();
    let is_port = ["COM", "LPT"].iter().any(|port| {
        let number = device.strip_prefix(port);
        number.is_some_and(|number| number.chars().count() == 1 && !number.starts_with('0'))
    });
    match name {
        "" => "Preset".to_owned(),
        _ if is_port || ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) => {
            format!("_{name}")
        }
        name => name.to_owned(),
    }
}

fn is_toml(path: &Path) -> bool {
    has_extension(path, "toml")
}

/// Lists the files in a folder that are `wanted` by their names. A folder that is
/// not there is empty.
pub(super) fn look_in<T>(
    folder: &Path,
    known: &mut Known<T>,
    wanted: impl Fn(&Path) -> bool,
    read: impl Fn(&Path) -> Option<T>,
) -> io::Result<Vec<Arc<T>>> {
    let files = match fs::read_dir(folder) {
        Ok(files) => files,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            known.clear();
            return Ok(Vec::new());
        }
        Err(error) => return Err(error),
    };
    let mut found = Known::new();
    let mut all = Vec::new();
    for file in files {
        let path = file?.path();
        let hidden = path.file_name().is_some_and(|name| {
            let name: &OsStr = name;
            name.as_encoded_bytes().starts_with(b".")
        });
        if hidden || !wanted(&path) || path.is_dir() {
            continue;
        }
        let stamp = Stamp::of(&path);
        let entry = match known.remove(&path) {
            Some((old, entry)) if old == stamp => entry,
            _ => match read(&path) {
                Some(entry) => Arc::new(entry),
                None => continue,
            },
        };
        all.push(entry.clone());
        found.insert(path, (stamp, entry));
    }
    *known = found;
    Ok(all)
}

fn read_entry(path: &Path) -> Entry {
    let contents = files::read(path);
    let name = contents
        .as_ref()
        .ok()
        .and_then(|(preset, _)| display_name(&preset.name));
    Entry {
        name: name.unwrap_or_else(|| stem(path)),
        path: path.to_owned(),
        contents,
    }
}

fn read_kept(path: &Path) -> Option<Kept> {
    Some(Kept {
        id: draft_id(path)?,
        draft: read_draft(path).map(Arc::new),
    })
}

fn read_draft(path: &Path) -> Result<Draft, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let mut draft: Draft =
        toml::from_str(&text).map_err(|error| error.message().replace('\n', " "))?;
    draft.preset.upgrade();
    Ok(draft)
}

fn write_draft(path: &Path, draft: &Draft) -> Result<(), String> {
    let text = toml::to_string(draft).map_err(|error| error.to_string())?;
    files::replace(path, &text).map_err(|error| error.to_string())
}

/// The time a kept draft is from. Live ones have none.
fn draft_id(path: &Path) -> Option<u64> {
    path.file_stem()?.to_str()?.parse().ok()
}

/// Locks a file, or fails if another application has. The lock is absent on
/// systems that have none; then only several applications at once are a problem.
pub(super) fn lock(path: &Path) -> Result<Option<fs::File>, ()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|_| ())?;
    }
    let mut options = fs::File::options();
    let file = options.create(true).truncate(false).write(true).open(path);
    let file = file.map_err(|_| ())?;
    match file.try_lock() {
        Ok(()) => Ok(Some(file)),
        Err(fs::TryLockError::WouldBlock) => Err(()),
        Err(fs::TryLockError::Error(_)) => Ok(None),
    }
}

/// Moves a file within a file system, never replacing anything.
pub(super) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::hard_link(from, to) {
        Ok(()) => fs::remove_file(from),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Err(error),
        // Not every file system has links.
        Err(_) if !fs::exists(to)? => fs::rename(from, to),
        Err(_) => Err(io::ErrorKind::AlreadyExists.into()),
    }
}

fn remove_if_there(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The name a deleted file had.
fn original_name(path: &Path) -> PathBuf {
    let name = path.file_name().unwrap_or_default();
    let text = name.to_string_lossy();
    match text.split_once(' ') {
        Some((time, name)) if time.bytes().all(|b| b.is_ascii_digit()) => name.into(),
        _ => name.into(),
    }
}

/// When a preset was deleted.
#[must_use]
pub fn deleted_at(path: &Path) -> Option<u64> {
    let name = path.file_name()?.to_str()?;
    name.split_once(' ')?.0.parse().ok()
}

/// Name of a file without its extension.
#[must_use]
pub fn stem(path: &Path) -> String {
    lossy(path.file_stem())
}

fn file_name(path: &Path) -> String {
    lossy(path.file_name())
}

fn lossy(name: Option<&OsStr>) -> String {
    name.unwrap_or_default().to_string_lossy().into_owned()
}

/// Milliseconds since 1970.
#[must_use]
pub fn now() -> u64 {
    millis(SystemTime::now())
}

fn millis(time: SystemTime) -> u64 {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or(Duration::ZERO);
    u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
}
