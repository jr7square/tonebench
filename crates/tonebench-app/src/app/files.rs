//! Presets on disk. All work happens on other threads.

use std::{
    fs, io,
    io::Write as _,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, RecvTimeoutError},
    },
    thread::JoinHandle,
    time::Duration,
};

use eframe::egui;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle};
use tempfile::TempPath;
use tonebench_engine::{Preset, PresetError};

use super::{
    effects::FileNeed,
    library::{
        bundle,
        folder::{Folder, Listing},
        models::{Attempt, Model, Purpose, Shelf},
    },
    sentence,
    session::ChosenFile,
};
use crate::gear::{Look, Stomp};

const EXTENSION: &str = "toml";
/// Far more than any preset needs. Larger files are something else.
pub const LARGEST_PRESET: u64 = 1 << 20;
/// Time between looks for changes made by other programs.
const LOOK: Duration = Duration::from_secs(2);

/// What may be replaced when saving.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// Nothing; the file must not exist yet.
    Never,
    /// Only a file that still holds this text.
    IfUnchanged(String),
    /// Anything, because the player said so.
    Always,
}

/// Why a preset was not saved. Whatever was there is untouched.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Saving would replace something that the caller did not expect.
    #[error("the file already exists")]
    WouldOverwrite,
    /// The system refused.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// The preset could not be written.
    #[error(transparent)]
    Preset(#[from] PresetError),
}

/// A complete preset that is on the disk but does not have its name yet.
pub struct Prepared {
    file: TempPath,
    /// What it holds.
    pub text: String,
}

impl Prepared {
    /// Writes a preset to a file that will be called something in `folder`.
    pub fn new(folder: &Path, preset: &Preset) -> Result<Self, SaveError> {
        static COUNT: AtomicU64 = AtomicU64::new(0);
        fs::create_dir_all(folder)?;
        let count = COUNT.fetch_add(1, Ordering::Relaxed);
        let name = format!(".save-{}-{count}.tmp", std::process::id());
        let path = folder.join(name);
        preset.write(&path)?;
        let file = TempPath::try_from_path(&path)?;
        // Renaming may reach the disk before the contents do, which would
        // leave an empty file if the power failed in between.
        fs::File::options().write(true).open(&file)?.sync_all()?;
        let text = fs::read_to_string(&file)?;
        // Never put something in place of a good preset that cannot be opened.
        Preset::from_toml(&text)?;
        Ok(Self { file, text })
    }

    /// Gives it a name, or returns it for another try if that is taken.
    pub fn name(self, path: &Path) -> io::Result<Result<String, Self>> {
        let Self { file, text } = self;
        match file.persist_noclobber(path) {
            Ok(()) => {
                sync_folder_of(path);
                Ok(Ok(text))
            }
            Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
                let file = error.path;
                Ok(Err(Self { file, text }))
            }
            Err(error) => Err(error.error),
        }
    }

    fn replace(self, path: &Path) -> Result<String, SaveError> {
        self.file
            .persist(path)
            .map_err(|error| SaveError::Io(error.error))?;
        sync_folder_of(path);
        Ok(self.text)
    }
}

/// Makes a rename last. Not every system can, and the file is safe either way.
fn sync_folder_of(path: &Path) {
    if let Some(folder) = path.parent()
        && let Ok(folder) = fs::File::open(folder)
    {
        let _ = folder.sync_all();
    }
}

/// Writes a preset and returns the text the file now holds.
pub fn save(path: &Path, preset: &Preset, overwrite: &Overwrite) -> Result<String, SaveError> {
    let path = &follow_links(path);
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    let new = Prepared::new(folder, preset)?;
    let must_be_new = match overwrite {
        Overwrite::Always => false,
        Overwrite::Never => true,
        Overwrite::IfUnchanged(expected) => match fs::read(path) {
            Ok(found) if found == expected.as_bytes() => false,
            Ok(_) => return Err(SaveError::WouldOverwrite),
            Err(error) if error.kind() == io::ErrorKind::NotFound => true,
            Err(error) => return Err(error.into()),
        },
    };
    if must_be_new {
        new.name(path)?.map_err(|_| SaveError::WouldOverwrite)
    } else {
        new.replace(path)
    }
}

/// Reads a preset, also returning its text to recognise later changes.
pub fn read(path: &Path) -> Result<(Preset, String), String> {
    let path = &follow_links(path);
    let text = || {
        let about = fs::metadata(path).map_err(|error| error.to_string())?;
        if !about.is_file() {
            return Err("not a file".to_owned());
        }
        if about.len() > LARGEST_PRESET {
            return Err("too large to be a preset".to_owned());
        }
        fs::read_to_string(path).map_err(|error| match error.kind() {
            io::ErrorKind::InvalidData => "not a preset".to_owned(),
            _ => error.to_string(),
        })
    };
    let mut before = text()?;
    loop {
        let preset = Preset::read(path).map_err(|error| reason(&error))?;
        // The text must be that of the preset, or a change by another program
        // in this moment would later be overwritten unnoticed.
        let after = text()?;
        if after == before {
            return Ok((preset, after));
        }
        before = after;
    }
}

/// What is wrong, on one line.
pub fn reason(error: &PresetError) -> String {
    match error {
        PresetError::Io { reason, .. } => reason.clone(),
        PresetError::Parse(error) => error.message().replace('\n', " "),
        error => error.to_string(),
    }
}

/// A preset behind a symbolic link is replaced itself, not the link, and its
/// relative paths start from where it really is.
fn follow_links(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| path.to_owned())
}

/// Replaces a file so that it holds either the old or the new text, even if
/// the computer stops halfway.
pub fn replace(path: &Path, text: &str) -> io::Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    fs::create_dir_all(folder)?;
    let mut file = tempfile::NamedTempFile::new_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    file.persist(path)?;
    sync_folder_of(path);
    Ok(())
}

/// Whether the name of a file ends like this.
#[must_use]
pub fn has_extension(path: &Path, extension: &str) -> bool {
    path.extension()
        .is_some_and(|found| found.eq_ignore_ascii_case(extension))
}

/// Adds an extension unless it is there.
#[must_use]
pub fn with_extension(path: PathBuf, extension: &str) -> PathBuf {
    if has_extension(&path, extension) {
        return path;
    }
    let mut path = path.into_os_string();
    path.push(".");
    path.push(extension);
    path.into()
}

/// Whether this looks like a preset, or like one packed with its files.
#[must_use]
pub fn is_preset(path: &Path) -> bool {
    has_extension(path, EXTENSION) || has_extension(path, bundle::EXTENSION)
}

/// Where this application keeps its files.
#[must_use]
pub fn config_folder() -> Option<PathBuf> {
    let absolute = |name| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let config = if cfg!(windows) {
        absolute("APPDATA")
    } else if cfg!(target_os = "macos") {
        std::env::home_dir().map(|home| home.join("Library/Application Support"))
    } else {
        absolute("XDG_CONFIG_HOME")
            .or_else(|| std::env::home_dir().map(|home| home.join(".config")))
    };
    config.map(|config| config.join("tonebench"))
}

/// A native file dialog the player asked for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Dialog {
    /// Choose a preset to open.
    Open,
    /// Choose where to save.
    Save {
        /// Suggested name, without extension.
        name: String,
    },
    /// Choose a preset to copy into the library.
    Import,
    /// Choose where to put a copy of a preset for use elsewhere.
    Export {
        /// Suggested name, without extension.
        name: String,
    },
    /// Choose amps or cabinets to add.
    Models {
        /// Which of them.
        need: FileNeed,
        /// Where to start looking.
        folder: Option<PathBuf>,
        /// The section they are for, if that is one for pedals.
        stomp: Option<Stomp>,
        /// What they are for.
        purpose: Purpose,
    },
}

/// A preset that is now in the library.
#[derive(Debug)]
pub struct Added {
    /// Where it is.
    pub path: PathBuf,
    /// What it holds.
    pub preset: Preset,
    /// Its text.
    pub text: String,
}

/// Finished work.
#[derive(Debug)]
pub enum Done {
    /// Nothing that anyone needs to know.
    Nothing,
    /// The player closed the dialog without choosing.
    Cancelled,
    /// The player chose where to save.
    SaveTo(PathBuf),
    /// The player chose a preset to open.
    OpenFrom(PathBuf),
    /// The player chose a preset to import.
    ImportFrom(PathBuf),
    /// The player chose where to export to.
    ExportTo(PathBuf),
    /// The player chose amps or cabinets to add.
    Chosen(Vec<PathBuf>, Option<Stomp>, Purpose),
    /// The amps and cabinets are different from before.
    Models(Vec<Arc<Model>>),
    /// Amps and cabinets were added, or not.
    ModelsAdded(Vec<Attempt>),
    /// An amp or cabinet with this name was moved to the deleted ones.
    ModelRemoved(String, io::Result<PathBuf>),
    /// A deleted amp or cabinet is back.
    ModelPutBack(io::Result<PathBuf>),
    /// A preset was read.
    Read(PathBuf, Result<(Preset, String), String>),
    /// A preset was written. Has the ticket it was given, and where it is with
    /// the file's text.
    Wrote(u64, Result<(PathBuf, String), SaveError>),
    /// The library is different from before.
    Listed(Listing),
    /// Edits from a session that ended unexpectedly were found.
    Recovered(u64),
    /// A preset in the library was given another name.
    Renamed {
        /// Where it was.
        from: PathBuf,
        /// What it is called now.
        name: String,
        /// Where it is, with its text.
        result: Result<(PathBuf, String), SaveError>,
    },
    /// A copy of a preset in the library was made.
    Duplicated(Result<Added, String>),
    /// A preset came from elsewhere.
    Imported(Result<Added, String>),
    /// A preset was exported, leaving out these files because they are missing.
    Exported(PathBuf, Preset, Result<Vec<String>, SaveError>),
    /// A preset with this name was moved to the deleted ones.
    Deleted(String, io::Result<PathBuf>),
    /// A deleted preset is back.
    PutBack(io::Result<PathBuf>),
    /// Unsaved edits are only in memory.
    NotKept(String),
    /// The edits that closing would lose are on disk under this number, or not.
    LastKept(u64, Result<(), String>),
    /// The presets that come with the application could not be added.
    NoStarter(String),
    /// Something was not finished because of a bug, or cannot be told.
    Crashed,
    /// What the gear of a capture looks like, if that could be told.
    Recognised(ChosenFile, Option<Look>),
    /// The copy for after a crash is up to date, or could not be written.
    Guarded(Result<(), String>),
}

enum Message {
    /// A job or dialog is over.
    Finished(Done),
    /// Something else happened.
    News(Done),
}

type Job<T> = Box<dyn FnOnce(&mut Option<T>) -> Done + Send>;

/// A thread that looks after a folder, if there is one.
struct Worker<T> {
    jobs: Option<mpsc::Sender<Job<T>>>,
    thread: Option<JoinHandle<()>>,
}

/// Runs work whose bugs must not take the thread along, on which everything
/// after it depends. Returns nothing if it panics.
pub fn attempt<T>(work: impl FnOnce() -> T) -> Option<T> {
    catch_unwind(AssertUnwindSafe(work)).ok()
}

impl<T: 'static> Worker<T> {
    fn start(work: impl FnOnce(&mpsc::Receiver<Job<T>>) + Send + 'static) -> Self {
        let (jobs, queue) = mpsc::channel();
        Self {
            jobs: Some(jobs),
            thread: Some(std::thread::spawn(move || work(&queue))),
        }
    }

    /// Returns whether there will be an answer.
    fn send(&self, job: Job<T>) -> bool {
        self.jobs
            .as_ref()
            .is_some_and(|jobs| jobs.send(job).is_ok())
    }
}

/// Does everything that touches the disk, away from the interface.
///
/// Work on presets happens in the order it was asked for, and so does work on
/// amps and cabinets. Neither holds up the other, nor do dialogs.
pub struct Files {
    sender: mpsc::Sender<Message>,
    receiver: mpsc::Receiver<Message>,
    presets: Worker<Folder>,
    models: Worker<Shelf>,
    /// Long work that must be finished before the application ends.
    helpers: Vec<JoinHandle<()>>,
    waiting: usize,
    asking: bool,
    /// Whether something has crashed that someone may still wait for.
    crashed: bool,
    library: Option<PathBuf>,
}

impl Files {
    /// Starts working, with a library in `folder` if there is one.
    #[must_use]
    pub fn start(ctx: &egui::Context, folder: Option<PathBuf>) -> Self {
        let (sender, receiver) = mpsc::channel();
        let library = folder.clone();
        let presets = {
            let (tell, folder) = (teller(&sender, ctx), folder.clone());
            Worker::start(move |queue| work_on_presets(queue, folder, &tell))
        };
        let models = {
            let tell = teller(&sender, ctx);
            Worker::start(move |queue| work_on_models(queue, folder, &tell))
        };
        Self {
            sender,
            receiver,
            presets,
            models,
            helpers: Vec::new(),
            // The first looks at the library.
            waiting: 2,
            asking: false,
            crashed: false,
            library,
        }
    }

    /// Whether an operation is running or a dialog is open.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.waiting > 0 || self.asking
    }

    /// Whether a dialog is open.
    #[must_use]
    pub fn is_asking(&self) -> bool {
        self.asking
    }

    /// Where the library is, if there is one.
    #[must_use]
    pub fn library(&self) -> Option<&Path> {
        self.library.as_deref()
    }

    /// Whether something crashed and all the rest is finished. Then nobody will
    /// get an answer who is still waiting for one. Says so once.
    pub fn take_crash(&mut self) -> bool {
        self.waiting == 0 && std::mem::take(&mut self.crashed)
    }

    /// Takes the result of a finished operation.
    pub fn poll(&mut self) -> Option<Done> {
        let message = self.receiver.try_recv().ok()?;
        let (Message::News(done) | Message::Finished(done)) = &message;
        self.crashed |= matches!(done, Done::Crashed);
        match message {
            Message::News(done) => Some(done),
            Message::Finished(done) => {
                match done {
                    Done::Cancelled
                    | Done::SaveTo(_)
                    | Done::OpenFrom(_)
                    | Done::ImportFrom(_)
                    | Done::ExportTo(_)
                    | Done::Chosen(..) => self.asking = false,
                    _ => self.waiting = self.waiting.saturating_sub(1),
                }
                Some(done)
            }
        }
    }

    /// Reads a preset.
    pub fn read(&mut self, path: PathBuf) {
        self.send(Box::new(move |_| {
            let result = read(&path);
            Done::Read(path, result)
        }));
    }

    /// Writes a preset to a file.
    pub fn write(&mut self, ticket: u64, path: PathBuf, preset: Preset, overwrite: Overwrite) {
        self.send(Box::new(move |folder| {
            let mut preset = preset;
            bundle::note_contents(&mut preset);
            let kept = match (folder, &overwrite) {
                (Some(folder), Overwrite::Always) => folder.keep_replaced(&path),
                _ => Ok(()),
            };
            let result = kept
                .map_err(SaveError::from)
                .and_then(|()| save(&path, &preset, &overwrite));
            Done::Wrote(ticket, result.map(|text| (path, text)))
        }));
    }

    /// Does something with the library. Nothing happens if there is none.
    pub fn with_library(&mut self, work: impl FnOnce(&mut Folder) -> Done + Send + 'static) {
        self.send(Box::new(move |folder| {
            folder.as_mut().map_or(Done::Nothing, work)
        }));
    }

    /// Does something with the amps and cabinets. Nothing happens if there is no
    /// folder for them.
    pub fn with_models(&mut self, work: impl FnOnce(&mut Shelf) -> Done + Send + 'static) {
        let job = Box::new(|shelf: &mut Option<Shelf>| shelf.as_mut().map_or(Done::Nothing, work));
        self.waiting += usize::from(self.models.send(job));
    }

    fn send(&mut self, job: Job<Folder>) {
        self.waiting += usize::from(self.presets.send(job));
    }

    /// Does something that may take long, next to everything else.
    pub fn alongside(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        self.waiting += 1;
        self.helpers.retain(|helper| !helper.is_finished());
        let work = move || attempt(work).unwrap_or(Done::Crashed);
        self.helpers.push(run(&self.sender, ctx, work));
    }

    /// Shows a native dialog. This must be called on the main thread, as some
    /// systems insist, but does not wait for the player.
    pub fn show<W>(&mut self, ctx: &egui::Context, dialog: Dialog, window: &W)
    where
        W: HasWindowHandle + HasDisplayHandle,
    {
        type Answer = fn(PathBuf) -> Done;
        let mut picker = rfd::AsyncFileDialog::new().set_parent(window);
        let preset: &[&str] = &[EXTENSION];
        let (opens, answer): (bool, Box<dyn FnOnce(PathBuf) -> Done + Send>) = match dialog {
            Dialog::Models {
                need,
                folder,
                stomp,
                purpose,
            } => {
                let name = stomp.map_or(need.name, Stomp::name);
                // Some systems tell upper from lower case here.
                let upper = need.extension.to_uppercase();
                picker = picker.set_title(format!("Add {name} models")).add_filter(
                    format!("{} models", sentence(&name)),
                    &[need.extension, &upper],
                );
                if let Some(folder) = folder {
                    picker = picker.set_directory(folder);
                }
                self.asking = true;
                let picked = picker.pick_files();
                run(&self.sender, ctx, move || {
                    pollster::block_on(picked).map_or(Done::Cancelled, |files| {
                        let files = files.iter().map(|file| file.path().to_owned());
                        Done::Chosen(files.collect(), stomp, purpose)
                    })
                });
                return;
            }
            Dialog::Open => {
                picker = picker
                    .set_title("Open preset")
                    .add_filter("Tonebench preset", preset);
                (true, Box::new(Done::OpenFrom as Answer))
            }
            Dialog::Import => {
                picker = picker
                    .set_title("Import preset")
                    .add_filter("Tonebench presets", &[bundle::EXTENSION, EXTENSION]);
                (true, Box::new(Done::ImportFrom as Answer))
            }
            Dialog::Save { name } => {
                picker = picker
                    .set_title("Save preset")
                    .add_filter("Tonebench preset", preset)
                    .set_file_name(format!("{name}.{EXTENSION}"));
                let answer = |path| Done::SaveTo(with_extension(path, EXTENSION));
                (false, Box::new(answer))
            }
            Dialog::Export { name } => {
                picker = picker
                    .set_title("Export preset")
                    .add_filter(
                        "Preset with its captures and cabinets",
                        &[bundle::EXTENSION],
                    )
                    .add_filter("Preset only", preset)
                    .set_file_name(format!("{name}.{}", bundle::EXTENSION));
                let answer = |path: PathBuf| {
                    let path = if is_preset(&path) {
                        path
                    } else {
                        with_extension(path, bundle::EXTENSION)
                    };
                    Done::ExportTo(path)
                };
                (false, Box::new(answer))
            }
        };
        self.asking = true;
        // Not waited for when closing: the player may never answer.
        if opens {
            let picked = picker.pick_file();
            run(&self.sender, ctx, move || {
                pollster::block_on(picked)
                    .map_or(Done::Cancelled, |file| answer(file.path().to_owned()))
            });
        } else {
            let picked = picker.save_file();
            run(&self.sender, ctx, move || {
                pollster::block_on(picked)
                    .map_or(Done::Cancelled, |file| answer(file.path().to_owned()))
            });
        }
    }

    /// Stands in for the player's answer to a dialog.
    #[cfg(test)]
    pub fn answer(&mut self, done: Done) {
        self.sender.send(Message::Finished(done)).unwrap();
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        // Finish everything that was asked for before the process ends.
        self.presets.jobs = None;
        self.models.jobs = None;
        let workers = [self.presets.thread.take(), self.models.thread.take()];
        for thread in workers.into_iter().flatten().chain(self.helpers.drain(..)) {
            let _ = thread.join();
        }
    }
}

fn run(
    sender: &mpsc::Sender<Message>,
    ctx: &egui::Context,
    work: impl FnOnce() -> Done + Send + 'static,
) -> JoinHandle<()> {
    let (sender, ctx) = (sender.clone(), ctx.clone());
    std::thread::spawn(move || {
        // Nobody listens any more if the application is closing.
        let _ = sender.send(Message::Finished(work()));
        ctx.request_repaint();
    })
}

/// Passes messages on to the interface.
fn teller(sender: &mpsc::Sender<Message>, ctx: &egui::Context) -> impl Fn(Message) + use<> {
    let (sender, ctx) = (sender.clone(), ctx.clone());
    move |message| {
        // Nobody listens any more if the application is closing.
        let _ = sender.send(message);
        ctx.request_repaint();
    }
}

fn work_on_presets(
    queue: &mpsc::Receiver<Job<Folder>>,
    folder: Option<PathBuf>,
    tell: &impl Fn(Message),
) {
    let look = |folder: &mut Folder| folder.look().map(Done::Listed);
    let recover = |folder: &mut Option<Folder>| {
        let recovered = folder.as_mut().and_then(Folder::recover);
        recovered.map_or(Done::Nothing, Done::Recovered)
    };
    work(
        Box::new(recover),
        queue,
        folder.map(Folder::open),
        look,
        tell,
    );
}

fn work_on_models(
    queue: &mpsc::Receiver<Job<Shelf>>,
    folder: Option<PathBuf>,
    tell: &impl Fn(Message),
) {
    let look = |shelf: &mut Shelf| shelf.look().map(Done::Models);
    let first = Box::new(|_: &mut Option<Shelf>| Done::Nothing);
    work(first, queue, folder.map(Shelf::open), look, tell);
}

/// Does the first job and then those in the queue, and looks for changes in the
/// folder after each job and now and then in between.
fn work<T>(
    first: Job<T>,
    queue: &mpsc::Receiver<Job<T>>,
    mut folder: Option<T>,
    look: impl Fn(&mut T) -> Option<Done>,
    tell: &impl Fn(Message),
) {
    let mut job = Ok(first);
    let mut blind = false;
    loop {
        let done = match job {
            Ok(job) => Some(attempt(|| job(&mut folder)).unwrap_or(Done::Crashed)),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return,
        };
        match attempt(|| folder.as_mut().and_then(&look)) {
            Some(Some(news)) => tell(Message::News(news)),
            Some(None) => {}
            // It will probably happen every time, which need not be said.
            None if std::mem::replace(&mut blind, true) => {}
            None => tell(Message::News(Done::Crashed)),
        }
        if let Some(done) = done {
            tell(Message::Finished(done));
        }
        job = if folder.is_some() {
            queue.recv_timeout(LOOK)
        } else {
            queue.recv().map_err(|_| RecvTimeoutError::Disconnected)
        };
    }
}

/// The word before `noun`.
#[must_use]
pub fn article(noun: &str) -> &'static str {
    if noun.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        "a"
    }
}

#[cfg(test)]
mod tests {
    #[cfg(unix)]
    use tonebench_engine::{PresetBlock, PresetFile};

    use super::*;

    fn contents(folder: &Path) -> Vec<(String, String)> {
        let mut files: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|entry| {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_string_lossy().into_owned();
                (name, fs::read_to_string(path).unwrap())
            })
            .collect();
        files.sort();
        files
    }

    fn preset(name: &str) -> Preset {
        Preset::new(name, Vec::new())
    }

    fn name(path: &Path) -> String {
        read(path).unwrap().0.name
    }

    #[test]
    fn never_replaces_a_file_the_player_did_not_mean() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lead.toml");
        fs::write(&path, "precious").unwrap();
        for overwrite in [
            Overwrite::Never,
            Overwrite::IfUnchanged("something else".to_owned()),
        ] {
            let result = save(&path, &preset("two"), &overwrite);
            assert!(matches!(result, Err(SaveError::WouldOverwrite)));
            // Also checks that no temporary file stays behind.
            let expected = [("lead.toml".to_owned(), "precious".to_owned())];
            assert_eq!(contents(folder.path()), expected);
        }
        let expected = Overwrite::IfUnchanged("precious".to_owned());
        let text = save(&path, &preset("two"), &expected).unwrap();
        save(&path, &preset("three"), &Overwrite::IfUnchanged(text)).unwrap();
        assert_eq!(name(&path), "three");
        let text = save(&path, &preset("four"), &Overwrite::Always).unwrap();
        fs::remove_file(&path).unwrap();
        save(&path, &preset("five"), &Overwrite::IfUnchanged(text)).unwrap();
        assert_eq!(name(&path), "five");
    }

    #[test]
    fn creates_missing_folders() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b/clean.toml");
        save(&path, &preset("x"), &Overwrite::Never).unwrap();
        assert_eq!(name(&path), "x");
        replace(&folder.path().join("c/settings.toml"), "y").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn saving_through_a_link_keeps_the_link_and_finds_captures() {
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        fs::create_dir(&real).unwrap();
        fs::write(real.join("amp.nam"), "").unwrap();
        fs::write(real.join("x.toml"), "").unwrap();
        let link = folder.path().join("link.toml");
        std::os::unix::fs::symlink(real.join("x.toml"), &link).unwrap();
        let block = PresetBlock {
            effect: "nam".to_owned(),
            bypassed: false,
            file: Some(PresetFile {
                path: real.join("amp.nam"),
                sha256: None,
            }),
            ..PresetBlock::default()
        };
        let linked = Preset::new("x", vec![block]);
        save(&link, &linked, &Overwrite::Always).unwrap();
        assert!(link.is_symlink());
        assert_eq!(read(&link).unwrap().0, linked);
    }
}
