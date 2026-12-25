//! Presets on disk. All work happens on other threads.

use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::mpsc,
};

use eframe::egui;
use tonebench_engine::{BlockId, Preset, PresetError};

use super::effects::FileNeed;

const EXTENSION: &str = "toml";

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

/// Writes a preset and returns the text the file now holds.
fn save(path: &Path, preset: &Preset, overwrite: &Overwrite) -> Result<String, SaveError> {
    let path = &follow_links(path);
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    fs::create_dir_all(folder)?;
    let mut reserved = false;
    let mut reserve = || match fs::File::create_new(path) {
        Ok(_) => {
            reserved = true;
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
            Err(SaveError::WouldOverwrite)
        }
        Err(error) => Err(error.into()),
    };
    match overwrite {
        Overwrite::Always => {}
        // Claiming the name first leaves no moment for someone else to.
        Overwrite::Never => reserve()?,
        Overwrite::IfUnchanged(expected) => match fs::read(path) {
            Ok(found) if found == expected.as_bytes() => {}
            Ok(_) => return Err(SaveError::WouldOverwrite),
            Err(error) if error.kind() == io::ErrorKind::NotFound => reserve()?,
            Err(error) => return Err(error.into()),
        },
    }
    if let Err(error) = preset.write(path) {
        if reserved {
            // It is ours and empty.
            let _ = fs::remove_file(path);
        }
        return Err(error.into());
    }
    Ok(fs::read_to_string(path)?)
}

/// Reads a preset, also returning its text to recognise later changes.
fn read(path: &Path) -> Result<(Preset, String), String> {
    let path = &follow_links(path);
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let preset = Preset::read(path).map_err(|error| match error {
        PresetError::Io { reason, .. } => reason,
        error => error.to_string(),
    })?;
    Ok((preset, text))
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
    Ok(())
}

/// Adds the preset extension unless it is there.
#[must_use]
pub fn with_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case(EXTENSION))
    {
        return path;
    }
    let mut path = path.into_os_string();
    path.push(".");
    path.push(EXTENSION);
    path.into()
}

/// Where presets are kept, if the system has a place for settings.
#[must_use]
pub fn preset_folder() -> Option<PathBuf> {
    config_folder().map(|folder| folder.join("presets"))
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
    /// Choose the file of a block.
    Pick {
        /// The block.
        id: BlockId,
        /// What it needs.
        need: FileNeed,
        /// Where to start looking.
        folder: Option<PathBuf>,
    },
}

/// Finished work.
#[derive(Debug)]
pub enum Done {
    /// The player closed the dialog without choosing.
    Cancelled,
    /// The player chose where to save.
    SaveTo(PathBuf),
    /// The player chose a file for a block.
    Picked(BlockId, PathBuf),
    /// A preset was read.
    Read(PathBuf, Result<(Preset, String), String>),
    /// A preset was written, and this is now the file's text.
    Wrote(Result<String, SaveError>),
}

/// Runs one file operation at a time in the background.
pub struct Files {
    sender: mpsc::Sender<Done>,
    receiver: mpsc::Receiver<Done>,
    busy: bool,
}

impl Default for Files {
    fn default() -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            sender,
            receiver,
            busy: false,
        }
    }
}

impl Files {
    /// Whether an operation is running.
    #[must_use]
    pub fn is_busy(&self) -> bool {
        self.busy
    }

    /// Takes the result of a finished operation.
    pub fn poll(&mut self) -> Option<Done> {
        let done = self.receiver.try_recv().ok()?;
        self.busy = false;
        Some(done)
    }

    /// Reads a preset.
    pub fn read(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.run(ctx, move || {
            let result = read(&path);
            Done::Read(path, result)
        });
    }

    /// Writes a preset.
    pub fn write(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        preset: Preset,
        overwrite: Overwrite,
    ) {
        self.run(ctx, move || Done::Wrote(save(&path, &preset, &overwrite)));
    }

    /// Shows a native dialog. This must be called on the main thread, as some
    /// systems insist, but does not wait for the player.
    pub fn show(&mut self, ctx: &egui::Context, dialog: Dialog, window: &eframe::Frame) {
        let mut picker = rfd::AsyncFileDialog::new().set_parent(window);
        if let Dialog::Pick { id, need, folder } = dialog {
            picker = picker
                .set_title(format!("Choose {} {}", article(need.name), need.name))
                .add_filter(need.name, &[need.extension]);
            if let Some(folder) = folder {
                picker = picker.set_directory(folder);
            }
            let picked = picker.pick_file();
            self.run(ctx, move || match pollster::block_on(picked) {
                Some(file) => Done::Picked(id, file.path().to_owned()),
                None => Done::Cancelled,
            });
            return;
        }
        picker = picker.add_filter("Tonebench preset", &[EXTENSION]);
        if let Some(folder) = preset_folder() {
            // The dialog can only start in a folder that exists.
            if fs::create_dir_all(&folder).is_ok() {
                picker = picker.set_directory(folder);
            }
        }
        match dialog {
            Dialog::Pick { .. } => {}
            Dialog::Open => {
                let picked = picker.set_title("Open preset").pick_file();
                self.run(ctx, move || match pollster::block_on(picked) {
                    Some(file) => {
                        let result = read(file.path());
                        Done::Read(file.path().to_owned(), result)
                    }
                    None => Done::Cancelled,
                });
            }
            Dialog::Save { name } => {
                let picked = picker
                    .set_title("Save preset")
                    .set_file_name(format!("{name}.{EXTENSION}"))
                    .save_file();
                self.run(ctx, move || match pollster::block_on(picked) {
                    Some(file) => Done::SaveTo(with_extension(file.path().to_owned())),
                    None => Done::Cancelled,
                });
            }
        }
    }

    /// Stands in for the player's answer to a dialog.
    #[cfg(test)]
    pub fn answer(&mut self, done: Done) {
        self.sender.send(done).unwrap();
    }

    fn run(&mut self, ctx: &egui::Context, work: impl FnOnce() -> Done + Send + 'static) {
        self.busy = true;
        let sender = self.sender.clone();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            // Nobody listens any more if the application is closing.
            let _ = sender.send(work());
            ctx.request_repaint();
        });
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
            params: std::collections::BTreeMap::new(),
        };
        let linked = Preset::new("x", vec![block]);
        save(&link, &linked, &Overwrite::Always).unwrap();
        assert!(link.is_symlink());
        assert_eq!(read(&link).unwrap().0, linked);
    }
}
