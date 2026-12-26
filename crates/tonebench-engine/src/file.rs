//! Effects loaded from files, away from the UI and audio threads.

use std::{
    collections::VecDeque,
    error::Error,
    fmt,
    io::{self, Read},
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    sync::mpsc::{Receiver, Sender, channel},
    thread,
};

use sha2::{Digest, Sha256};
use tonebench_dsp::{Descriptor, Effect};

use crate::{BlockId, PresetFile};

/// Files loaded at the same time.
const WORKERS: usize = 4;
/// Largest file read. Loaders may allow less.
const MAX_FILE: u64 = 64 << 20;

/// Any error a loader wants to report. Its message is shown to the player.
pub type LoadError = Box<dyn Error + Send + Sync>;

/// Creates an effect from a file for a sample rate in Hz.
pub type Loader = fn(&Path, f32) -> Result<Box<dyn Effect>, LoadError>;

/// An effect that needs a file, such as a capture or an impulse response.
pub struct FileKind {
    /// Identity and parameters. Its `create` function is not used: a block
    /// without a usable file passes sound through.
    pub descriptor: &'static Descriptor,
    /// Whether echoes may finish after a bypass or removal.
    pub rings_out: bool,
    /// Reads the file. Runs on a worker thread, so it may be slow.
    pub load: Loader,
}

/// The file behind a block.
#[derive(Clone, Debug)]
pub struct BlockFile {
    pub(crate) saved: PresetFile,
    pub(crate) status: FileStatus,
    /// Tells the latest request for this block from outdated ones.
    pub(crate) token: u64,
}

impl BlockFile {
    /// Where the file is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.saved.path
    }

    /// SHA-256 that its contents are expected to have, in hexadecimal. Known once
    /// it has been loaded, or from a preset.
    #[must_use]
    pub fn sha256(&self) -> Option<&str> {
        self.saved.sha256.as_deref()
    }

    /// Whether it can be heard.
    #[must_use]
    pub fn status(&self) -> &FileStatus {
        &self.status
    }
}

/// State of a block's file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FileStatus {
    /// Being read.
    Loading,
    /// In use.
    Ready,
    /// In use, but its contents are not those the preset was saved with.
    /// Choosing the file again accepts the new contents.
    Changed,
    /// Not found. The block passes sound through.
    Missing,
    /// Unusable for this reason. The block passes sound through.
    Failed(String),
}

impl FileStatus {
    /// Whether the player should be told about it.
    #[must_use]
    pub fn is_problem(&self) -> bool {
        !matches!(self, Self::Loading | Self::Ready)
    }
}

impl fmt::Display for FileStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Loading => f.write_str("loading"),
            Self::Ready => f.write_str("ready"),
            Self::Changed => f.write_str("file has changed since the preset was saved"),
            Self::Missing => f.write_str("file not found"),
            Self::Failed(reason) => write!(f, "cannot load file: {reason}"),
        }
    }
}

/// Stands in for an effect that has no usable file.
pub(crate) struct PassThrough;

impl Effect for PassThrough {
    fn set_param(&mut self, _: usize, _: f32) {}
    fn reset(&mut self) {}
    fn process(&mut self, _: &mut [f32], _: &mut [f32]) {}
}

pub(crate) struct Request {
    pub block: BlockId,
    pub token: u64,
    pub kind: &'static FileKind,
    pub path: PathBuf,
    pub values: Vec<f32>,
    pub sample_rate: f32,
}

pub(crate) struct Loaded {
    pub block: BlockId,
    pub token: u64,
    /// Parameters the effect was prepared with.
    pub values: Vec<f32>,
    pub result: Result<Contents, FileStatus>,
}

pub(crate) struct Contents {
    pub effect: Box<dyn Effect>,
    pub sha256: String,
}

/// Runs requests on short-lived worker threads.
pub(crate) struct Loads {
    waiting: VecDeque<Request>,
    running: usize,
    results: (Sender<Loaded>, Receiver<Loaded>),
    /// Results that `wait` received.
    received: Vec<Loaded>,
}

impl Loads {
    pub fn new() -> Self {
        Self {
            waiting: VecDeque::new(),
            running: 0,
            results: channel(),
            received: Vec::new(),
        }
    }

    pub fn request(&mut self, request: Request) {
        self.waiting.push_back(request);
    }

    pub fn is_busy(&self) -> bool {
        self.running > 0 || !self.waiting.is_empty() || !self.received.is_empty()
    }

    /// Returns finished files and starts waiting ones, skipping any that are
    /// no longer wanted.
    pub fn poll(&mut self, wanted: impl Fn(BlockId, u64) -> bool) -> Vec<Loaded> {
        let mut done = std::mem::take(&mut self.received);
        while let Ok(loaded) = self.results.1.try_recv() {
            self.running -= 1;
            done.push(loaded);
        }
        done.retain(|loaded| wanted(loaded.block, loaded.token));
        self.waiting
            .retain(|request| wanted(request.block, request.token));
        while self.running < WORKERS
            && let Some(request) = self.waiting.pop_front()
        {
            self.start(request);
        }
        done
    }

    /// Blocks until a running load finishes, if there is one.
    pub fn wait(&mut self) {
        if self.running > 0
            && let Ok(loaded) = self.results.1.recv()
        {
            self.running -= 1;
            self.received.push(loaded);
        }
    }

    fn start(&mut self, request: Request) {
        let (block, token) = (request.block, request.token);
        let results = self.results.0.clone();
        self.running += 1;
        let spawned = thread::Builder::new()
            .name("tonebench-load".to_owned())
            .spawn(move || {
                // A failed send means the controller is gone.
                let _ = results.send(request.run());
            });
        if let Err(error) = spawned {
            let _ = self.results.0.send(Loaded {
                block,
                token,
                values: Vec::new(),
                result: Err(FileStatus::Failed(error.to_string())),
            });
        }
    }
}

impl Request {
    fn run(self) -> Loaded {
        // File parsers meet arbitrary data; a crash in one must not leave the
        // block loading for ever.
        let result = catch_unwind(AssertUnwindSafe(|| self.read()))
            .unwrap_or_else(|_| Err(FileStatus::Failed("the loader crashed".to_owned())));
        Loaded {
            block: self.block,
            token: self.token,
            values: self.values,
            result,
        }
    }

    fn read(&self) -> Result<Contents, FileStatus> {
        let sha256 = hash(&self.path).map_err(|error| match error.kind() {
            io::ErrorKind::NotFound => FileStatus::Missing,
            _ => FileStatus::Failed(error.to_string()),
        })?;
        let mut effect = (self.kind.load)(&self.path, self.sample_rate)
            .map_err(|error| FileStatus::Failed(error.to_string()))?;
        prepare(effect.as_mut(), &self.values);
        Ok(Contents { effect, sha256 })
    }
}

/// Sets every parameter without ramps.
pub(crate) fn prepare(effect: &mut dyn Effect, values: &[f32]) {
    for (index, value) in values.iter().enumerate() {
        effect.set_param(index, *value);
    }
    effect.reset();
}

/// SHA-256 of a file, which must be of a kind and size that can be loaded.
fn hash(path: &Path) -> io::Result<String> {
    // Checked before opening, because opening a pipe can block for ever.
    if !std::fs::metadata(path)?.is_file() {
        return Err(io::Error::other("not a regular file"));
    }
    let mut file = std::fs::File::open(path)?.take(MAX_FILE + 1);
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 16];
    loop {
        match file.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => hasher.update(&buffer[..read]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    if file.limit() == 0 {
        let reason = format!("the file is larger than {} MB", MAX_FILE >> 20);
        return Err(io::Error::other(reason));
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}
