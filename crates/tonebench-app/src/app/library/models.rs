//! Amps and cabinets to choose from: those that come with the application, and
//! those the player added.
//!
//! They are the files in `captures`, in the application's folder, which is also
//! where imported presets put theirs. A file the player adds is copied there, so
//! that it stays when the original is moved or deleted.

use std::{
    collections::{HashMap, HashSet},
    fs,
    io::{self, Write as _},
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui;
use tempfile::NamedTempFile;
use tonebench_captures::{About, about_nam, is_full_rig, load_cab, load_nam};
use tonebench_dsp::{Descriptor, Kind};
use tonebench_engine::{BlockId, PresetBlock};

use super::{
    NoticeAction,
    bundle::{Limited, Unpacked, copy, hash_of},
    folder::{self, Known, look_in, place_among_deleted, safe_name, stem},
    starter,
};
use crate::{
    app::{
        Shell,
        document::Popup,
        effects,
        files::{Dialog, Done, attempt},
        sentence,
    },
    gear::{self, Look, Stomp},
};

/// Rate at which files are tried out before they are taken in.
const TRIAL_RATE: f32 = 48_000.0;
/// Longest name in a message, in characters.
const LONGEST_SHOWN: usize = 48;

/// Where the files are in the application's folder.
#[must_use]
pub fn captures_folder(root: &Path) -> PathBuf {
    root.join("captures")
}

/// Folder inside that one with the captures the player put in a section for pedals.
/// The others are where what they say puts them.
#[must_use]
pub fn stomp_folder(stomp: Stomp) -> &'static str {
    match stomp {
        Stomp::Overdrive => "overdrives",
        Stomp::Distortion => "distortions",
        Stomp::Fuzz => "fuzzes",
        Stomp::Compressor => "compressors",
        Stomp::Equalizer => "equalizers",
        Stomp::Wah => "wahs",
        Stomp::Boost => "boosts",
    }
}

/// The kind of pedal that a capture was put with, by where it is.
#[must_use]
pub fn stomp_at(path: &Path) -> Option<Stomp> {
    let folder = path.parent()?;
    let is_ours = folder.parent()?.file_name()? == "captures";
    let name = folder.file_name().filter(|_| is_ours)?;
    let mut stomps = Stomp::ALL.into_iter();
    stomps.find(|stomp| name == stomp_folder(*stomp))
}

/// The section for a file: the one it was put in, or else what it says or sounds
/// like. Reads and plays the file, so call it on a worker thread.
#[must_use]
pub fn section_of(effect: &Descriptor, path: &Path, about: &About) -> Kind {
    if effect.id != "nam" {
        return effect.kind;
    }
    let says = || {
        let is_pedal = about.kind.eq_ignore_ascii_case("pedal");
        is_pedal.then(|| gear::guess(path, about))
    };
    match stomp_at(path).or_else(says) {
        Some(stomp) => stomp.kind(),
        None if is_full_rig(path, about) => Kind::AmpCab,
        None => effect.kind,
    }
}

/// An amp, pedal or cabinet to choose.
#[derive(Debug)]
pub struct Model {
    /// Its file.
    pub path: PathBuf,
    /// The same without symbolic links, which is how presets are read.
    real: PathBuf,
    /// The effect that plays it.
    pub effect: &'static Descriptor,
    /// Its section in the gear drawer.
    pub kind: Kind,
    /// Display name.
    pub name: String,
    /// What it is, on a line or two.
    pub about: String,
    /// What the captured gear looks like, if that can be told.
    pub look: Option<Look>,
    /// SHA-256 of the file in hexadecimal.
    pub sha256: String,
    /// Whether it came with the application.
    pub included: bool,
    /// Everything it is called, in lower case.
    pub title: String,
}

impl Model {
    /// Finds out about a file. Reads all of it.
    fn read(path: &Path) -> Result<Self, String> {
        let effect = effects::for_file(path).ok_or("not a capture or cabinet")?;
        let sha256 = hash_of(path).map_err(|error| error.to_string())?;
        let about = if effect.id == "nam" {
            about_nam(path).map_err(|error| error.to_string())?
        } else {
            try_out(effect, path)?;
            About::default()
        };
        // A copy in a section is the player's own.
        let included = starter::included(&sha256).filter(|_| stomp_at(path).is_none());
        let kind = section_of(effect, path, &about);
        let is_amp_cab = kind == Kind::AmpCab;
        let look = gear::recognise(path, &about, kind);
        let name = label(path);
        let extra = if is_amp_cab {
            "full rig amp + cab no cab"
        } else {
            ""
        };
        let player = if Stomp::of(kind).is_some() {
            "nam pedal capture"
        } else {
            effect.name
        };
        let title = [
            name.as_str(),
            kind.plural(),
            player,
            extra,
            &about.name,
            &about.make,
            &about.model,
            &about.author,
        ];
        Ok(Self {
            title: title.join(" ").to_lowercase(),
            about: included
                .map_or_else(|| describe(effect, &about, look, is_amp_cab), str::to_owned),
            included: included.is_some(),
            real: fs::canonicalize(path).unwrap_or_else(|_| path.to_owned()),
            path: path.to_owned(),
            effect,
            kind,
            name,
            look,
            sha256,
        })
    }

    /// Whether this is the file a preset means by `path`.
    #[must_use]
    pub fn is_at(&self, path: &Path) -> bool {
        path == self.path || path == self.real
    }
}

/// What to call a file. Many captures have underscores where others have spaces.
#[must_use]
pub fn label(path: &Path) -> String {
    let stem = stem(path).replace('_', " ");
    let words: Vec<_> = stem.split_whitespace().collect();
    words.join(" ")
}

/// Puts what a file says about itself on one line.
fn describe(effect: &Descriptor, about: &About, look: Option<Look>, full_rig: bool) -> String {
    if effect.id != "nam" {
        return look
            .map_or("Cabinet impulse response", Look::about)
            .to_owned();
    }
    let model = format!("{} {}", about.make, about.model);
    let gear = match (model.trim(), look, full_rig) {
        ("", Some(look), true) => format!("{} (no cab needed)", look.about()),
        ("", Some(look), false) => look.about().to_owned(),
        ("", None, _) => "Amp capture".to_owned(),
        (model, _, true) => format!("{model} (no cab needed)"),
        (model, _, false) => model.to_owned(),
    };
    let tone = about.tone.replace('_', " ");
    let author = Some(&about.author).filter(|author| !author.is_empty());
    let author = author.map(|author| format!("captured by {author}"));
    let parts = [Some(gear), Some(tone), author];
    let parts: Vec<_> = (parts.into_iter().flatten())
        .filter(|part| !part.is_empty())
        .collect();
    let text = parts.join(", ").replace(char::is_control, " ");
    sentence(&text)
}

/// Loads a file as if to play it.
fn try_out(effect: &Descriptor, path: &Path) -> Result<(), String> {
    use tonebench_captures::Error;
    let load = if effect.id == "nam" {
        load_nam
    } else {
        load_cab
    };
    load(path, TRIAL_RATE).map(drop).map_err(|error| {
        let kind = match &error {
            Error::Nam(_) => "it is not a NAM capture that Tonebench can play",
            Error::Wav(_) => "it is not a WAV file that Tonebench can read",
            _ => return error.to_string(),
        };
        kind.to_owned()
    })
}

/// Something to put on the board.
#[derive(Clone, Debug)]
pub struct Gear {
    /// What it does.
    pub effect: &'static Descriptor,
    /// The capture or impulse response it plays.
    pub file: Option<PathBuf>,
    /// What it looks like, if not like the effect.
    pub look: Option<Look>,
}

impl From<&'static Descriptor> for Gear {
    fn from(effect: &'static Descriptor) -> Self {
        Self {
            effect,
            file: None,
            look: None,
        }
    }
}

impl From<&Model> for Gear {
    fn from(model: &Model) -> Self {
        Self {
            effect: model.effect,
            file: Some(model.path.clone()),
            look: model.look,
        }
    }
}

/// What a new model is for, besides being in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    /// Nothing yet.
    List,
    /// To be played by this block.
    Block(BlockId),
    /// To go on the board.
    Board,
}

/// What came of adding a file.
#[derive(Debug)]
pub struct Shelved {
    /// The model.
    pub model: Arc<Model>,
    /// Whether it had been there already.
    pub known: bool,
}

/// A file to add, the section for it if the player chose one, and why.
pub type Wish = (PathBuf, Option<Stomp>, Purpose);

/// A file that was to be added, why, and what came of it.
pub type Attempt = (PathBuf, Purpose, Result<Shelved, String>);

/// The folder with the models. Used on a thread of its own.
pub struct Shelf {
    root: PathBuf,
    /// Also the files that are of no use, so that they are read only once.
    known: [Known<Result<Arc<Model>, String>>; 1 + Stomp::ALL.len()],
    last: Option<Vec<Arc<Model>>>,
}

impl Shelf {
    /// Uses the application's folder.
    #[must_use]
    pub fn open(root: PathBuf) -> Self {
        Self {
            root,
            known: std::array::from_fn(|_| HashMap::new()),
            last: None,
        }
    }

    fn folder(&self) -> PathBuf {
        captures_folder(&self.root)
    }

    /// Looks what there is. Returns nothing if that is the same as last time.
    pub fn look(&mut self) -> Option<Vec<Arc<Model>>> {
        let models = self.scan();
        let same = self.last.as_ref().is_some_and(|last| {
            last.len() == models.len() && last.iter().zip(&models).all(|(a, b)| Arc::ptr_eq(a, b))
        });
        if same {
            return None;
        }
        self.last = Some(models.clone());
        Some(models)
    }

    /// Models by name. A folder that cannot be read has none.
    fn scan(&mut self) -> Vec<Arc<Model>> {
        let read = |path: &Path| {
            // One strange file must not hide all the others.
            let model = attempt(|| Model::read(path));
            let model = model.unwrap_or_else(|| Err("cannot be read".to_owned()));
            Some(model.map(Arc::new))
        };
        let all = self.folder();
        let stomps = Stomp::ALL.map(|stomp| (all.join(stomp_folder(stomp)), true));
        let mut models: Vec<Arc<Model>> = Vec::new();
        for ((folder, only_nam), known) in [(all, false)]
            .into_iter()
            .chain(stomps)
            .zip(&mut self.known)
        {
            let wanted = |path: &Path| {
                effects::for_file(path).is_some_and(|effect| !only_nam || effect.id == "nam")
            };
            let found = look_in(&folder, known, wanted, read).unwrap_or_default();
            let found = found
                .iter()
                .filter_map(|found| found.as_ref().as_ref().ok());
            models.extend(found.cloned());
        }
        models.sort_by_cached_key(|model| (model.name.to_lowercase(), model.path.clone()));
        models
    }

    /// Copies a file here, unless the same one is here already. Nothing is
    /// changed if it cannot be played. A capture goes into the section for `stomp`
    /// whatever it says about itself, also if another section has it.
    pub fn add(&mut self, from: &Path, stomp: Option<Stomp>) -> Result<Shelved, String> {
        let explain = |error: io::Error| error.to_string();
        let effect = effects::for_file(from).ok_or("it is not a capture, cabinet or preset")?;
        if stomp.is_some() && effect.id != "nam" {
            return Err("it is not a NAM capture".to_owned());
        }
        // Opening a pipe would wait for ever.
        if !fs::metadata(from).map_err(explain)?.is_file() {
            return Err("it is not a file".to_owned());
        }
        let source = fs::File::open(from).map_err(explain)?;
        let mut folder = self.folder();
        if let Some(stomp) = stomp {
            folder.push(stomp_folder(stomp));
        }
        let refused = |error: io::Error| format!("nothing can be written to its folder: {error}");
        fs::create_dir_all(&folder).map_err(refused)?;
        let mut file = NamedTempFile::new_in(&folder).map_err(refused)?;
        let mut total = 0;
        let sha256 = copy(Limited::new(source, &mut total), &mut file).map_err(explain)?;
        file.flush()
            .and_then(|()| file.as_file().sync_all())
            .map_err(refused)?;
        let same = |model: &Arc<Model>| {
            model.sha256 == sha256
                && model.effect.id == effect.id
                && match stomp {
                    Some(stomp) => model.kind == stomp.kind(),
                    None => stomp_at(&model.path).is_none(),
                }
        };
        if let Some(model) = self.scan().into_iter().find(same) {
            return Ok(Shelved { model, known: true });
        }
        // The copy, because the original may change in the meantime.
        try_out(effect, file.path())?;
        let extension = from.extension().unwrap_or_default().to_string_lossy();
        let name = (
            name_for(effect, from, file.path(), &folder, stomp),
            extension.to_lowercase(),
        );
        let new = Some((file, sha256));
        let path = Unpacked { name, new }
            .place(&folder, &mut Vec::new())
            .map_err(refused)?;
        let mut models = self.scan().into_iter();
        let model = models.find(|model| model.path == path);
        let known = false;
        model
            .map(|model| Shelved { model, known })
            .ok_or_else(|| "it cannot be read any more".to_owned())
    }

    /// Moves a model to the deleted ones. Returns where it is.
    pub fn remove(&self, model: &Model) -> io::Result<PathBuf> {
        let mut folder = self.folder();
        if let Some(stomp) = stomp_at(&model.path) {
            folder.push(stomp_folder(stomp));
        }
        if model.included || model.path.parent() != Some(&folder) {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let to = place_among_deleted(&folder, &model.path)?;
        folder::move_file(&model.path, &to)?;
        Ok(to)
    }

    /// Puts a deleted model back. Returns where it is.
    pub fn put_back(&self, path: &Path) -> io::Result<PathBuf> {
        // Next to the folder with the deleted ones, so in its section.
        let folder = path.parent().and_then(Path::parent);
        let folder = folder.map_or_else(|| self.folder(), Path::to_owned);
        folder::put_back(&folder, path)
    }
}

/// A name for a copy in `folder`, with that of the folder it came from if nothing
/// else tells what it is, as in `Orange/clean 2.nam`.
fn name_for(
    effect: &Descriptor,
    from: &Path,
    copy: &Path,
    folder: &Path,
    stomp: Option<Stomp>,
) -> String {
    let name = safe_name(&stem(from));
    let (about, extension) = if effect.id == "nam" {
        (about_nam(copy).unwrap_or_default(), "nam")
    } else {
        (About::default(), "wav")
    };
    let kind = stomp.map_or(effect.kind, Stomp::kind);
    let is_telling = |path: &Path| gear::is_telling(path, &about, kind);
    let here = folder.join(format!("{name}.{extension}"));
    match from.parent().and_then(Path::file_name) {
        Some(folder) if !is_telling(&here) && is_telling(from) => {
            safe_name(&format!("{} {name}", folder.to_string_lossy()))
        }
        _ => name,
    }
}

impl Shell {
    /// Copies the presets, amps and cabinets that come with the application into
    /// the library, unless they are there.
    pub fn add_included(&mut self) {
        let Some(root) = self.files.library().map(Path::to_owned) else {
            return;
        };
        self.files.with_models(move |_| {
            starter::install(&root).map_or_else(Done::NoStarter, |()| Done::Nothing)
        });
    }

    /// Asks for files with new models.
    pub(in crate::app) fn ask_for_models(
        &mut self,
        ctx: &egui::Context,
        effect: &Descriptor,
        stomp: Option<Stomp>,
        purpose: Purpose,
    ) {
        let Some(need) = effects::file_need(effect) else {
            return;
        };
        if !self.dialog_free(ctx) {
            return;
        }
        // What is in the library is in the list already.
        let own = self.files.library().map(captures_folder);
        let folder = self.store.settings.files.clone();
        self.dialog = Some(Dialog::Models {
            need,
            folder: folder.filter(|folder| Some(folder) != own.as_ref()),
            stomp,
            purpose,
        });
    }

    /// Takes files into the list and puts them to use. Without a library they
    /// are used where they are.
    pub(in crate::app) fn add_models(&mut self, ctx: &egui::Context, files: Vec<Wish>) {
        let Some((last, ..)) = files.last() else {
            return;
        };
        self.remember_folder(&last.clone());
        if self.files.library().is_none() {
            for (file, _, purpose) in files {
                self.use_in_place(ctx, file, purpose);
            }
            return;
        }
        self.library.adding += 1;
        self.files.with_models(move |shelf| {
            let attempts = files.into_iter().map(|(file, stomp, purpose)| {
                let result = shelf.add(&file, stomp);
                (file, purpose, result)
            });
            Done::ModelsAdded(attempts.collect())
        });
    }

    fn use_in_place(&mut self, ctx: &egui::Context, file: PathBuf, purpose: Purpose) {
        let Some(effect) = effects::for_file(&file) else {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            let text = format!("{} is not a capture, cabinet or preset", shorten(&name));
            self.notify(ctx, text);
            return;
        };
        let gear = Gear {
            file: Some(file),
            ..Gear::from(effect)
        };
        match purpose {
            Purpose::Block(id) => self.swap(ctx, id, &gear),
            // There is no list to keep it in.
            Purpose::List | Purpose::Board => self.add_after_selection(ctx, gear),
        }
    }

    pub(super) fn models_added(&mut self, ctx: &egui::Context, attempts: &[Attempt]) {
        self.library.adding = self.library.adding.saturating_sub(1);
        let mut used = HashSet::new();
        for (_, purpose, result) in attempts {
            let Ok(Shelved { model, known }) = result else {
                continue;
            };
            match purpose {
                Purpose::Block(id) if used.insert(*id) => {
                    self.swap(ctx, *id, &Gear::from(&**model));
                }
                Purpose::Board => self.add_after_selection(ctx, Gear::from(&**model)),
                Purpose::Block(_) | Purpose::List => {}
            }
            self.show_in_drawer(model, !known);
        }
        self.notify(ctx, summary(attempts));
    }

    /// Removes a model the player added, after asking if anything uses it.
    pub(in crate::app) fn remove_model(&mut self, model: &Arc<Model>) {
        let users = self.users(model);
        if users.is_empty() {
            self.remove_model_anyway(model.clone());
        } else {
            self.popup = Some(Popup::RemoveModel(model.clone(), users));
        }
    }

    pub(in crate::app) fn remove_model_anyway(&mut self, model: Arc<Model>) {
        self.files
            .with_models(move |shelf| Done::ModelRemoved(model.name.clone(), shelf.remove(&model)));
    }

    /// Names of the presets that play a model.
    fn users(&self, model: &Model) -> Vec<String> {
        let listing = &self.library.listing;
        let presets = (listing.presets.iter()).filter_map(|entry| {
            let (preset, _) = entry.contents.as_ref().ok()?;
            Some((&entry.name, preset))
        });
        let drafts = self.library.drafts();
        let drafts = (drafts.iter()).filter_map(|kept| kept.draft.as_ref().ok());
        let drafts = drafts.map(|draft| (&draft.preset.name, &draft.preset));
        let mut users: Vec<String> = Vec::new();
        for (name, preset) in presets.chain(drafts) {
            if uses(&preset.blocks, model) && !users.contains(name) {
                users.push(name.clone());
            }
        }
        let mut chain = self.session.chain().iter();
        let on_board = chain.any(|block| {
            let file = block.file.as_ref();
            file.is_some_and(|file| model.is_at(&file.path))
        });
        if on_board && !users.contains(&self.document.name) {
            users.insert(0, self.document.name.clone());
        }
        users
    }

    pub(super) fn model_removed(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        result: io::Result<PathBuf>,
    ) {
        let name = shorten(name);
        match result {
            Ok(path) => {
                let action = NoticeAction::PutBackModel(path);
                self.notify_with(ctx, format!("Removed {name}"), action);
            }
            Err(error) => {
                self.notify(ctx, format!("{name} was not removed. {}", sentence(&error)));
            }
        }
    }
}

fn uses(blocks: &[PresetBlock], model: &Model) -> bool {
    blocks.iter().any(|block| {
        let file = block.file.as_ref();
        file.is_some_and(|file| model.is_at(&file.path))
            || uses(&block.a, model)
            || uses(&block.b, model)
    })
}

/// Says what was added, and what was not and why.
fn summary(attempts: &[Attempt]) -> String {
    let file_name = |path: &Path| shorten(&path.file_name().unwrap_or_default().to_string_lossy());
    if let [(path, _, result)] = attempts {
        return match result {
            Ok(added) if added.known => format!("{} is already there", shorten(&added.model.name)),
            Ok(added) => format!("Added {}", shorten(&added.model.name)),
            Err(reason) => format!("{} was not added. {}", file_name(path), sentence(reason)),
        };
    }
    let count = |known| {
        let added = attempts
            .iter()
            .filter_map(|(_, _, result)| result.as_ref().ok());
        added.filter(|added| added.known == known).count()
    };
    let mut parts = Vec::new();
    match count(false) {
        0 => {}
        1 => parts.push("Added 1 model".to_owned()),
        new => parts.push(format!("Added {new} models")),
    }
    match count(true) {
        0 => {}
        1 => parts.push("1 was already there".to_owned()),
        known => parts.push(format!("{known} were already there")),
    }
    let failed = attempts.iter().filter(|(_, _, result)| result.is_err());
    let failed: Vec<_> = failed.map(|(path, _, _)| file_name(path)).collect();
    match &failed[..] {
        [] => {}
        [one] => parts.push(format!("{one} cannot be played")),
        [one, rest @ ..] => {
            parts.push(format!("{one} and {} more cannot be played", rest.len()));
        }
    }
    parts.join(". ")
}

/// Keeps a name from filling the window.
pub fn shorten(name: &str) -> String {
    if name.chars().count() <= LONGEST_SHOWN {
        return name.to_owned();
    }
    let start: String = name.chars().take(LONGEST_SHOWN - 1).collect();
    format!("{}\u{2026}", start.trim_end())
}
