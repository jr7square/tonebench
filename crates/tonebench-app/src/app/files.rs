//! Presets on disk. All work happens on other threads.

use std::{
    fs, io,
    io::Write as _,
    path::{Path, PathBuf},
    sync::mpsc,
};

use eframe::egui;
use tonebench_engine::Preset;

const EXTENSION: &str = "toml";

/// What may be replaced when writing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Overwrite {
    /// Nothing; the file must not exist yet.
    Never,
    /// Only a file that still holds this text.
    IfUnchanged(String),
    /// Anything, because the player said so.
    Always,
}

/// Why a file was not written. Whatever was there is untouched.
#[derive(Debug, thiserror::Error)]
pub enum SaveError {
    /// Writing would replace something that the caller did not expect.
    #[error("the file already exists")]
    WouldOverwrite,
    /// The system refused.
    #[error(transparent)]
    Io(#[from] io::Error),
}

/// Writes `text` so that `path` holds either the old or the new contents, even
/// if the computer stops halfway.
pub fn write(path: &Path, text: &str, overwrite: &Overwrite) -> Result<(), SaveError> {
    // Replace what a symbolic link points to, not the link.
    let path = fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = path
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    fs::create_dir_all(folder)?;
    if let Overwrite::IfUnchanged(expected) = overwrite {
        match fs::read(&path) {
            Ok(found) if found == expected.as_bytes() => {}
            Ok(_) => return Err(SaveError::WouldOverwrite),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return write(&path, text, &Overwrite::Never);
            }
            Err(error) => return Err(error.into()),
        }
    }
    let mut builder = tempfile::Builder::new();
    // Temporary files are private by default, but presets are not secrets.
    #[cfg(unix)]
    builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o644));
    let mut file = builder.prefix(".tonebench-").tempfile_in(folder)?;
    file.write_all(text.as_bytes())?;
    file.as_file().sync_all()?;
    let result = match overwrite {
        Overwrite::Never => file.persist_noclobber(&path),
        Overwrite::IfUnchanged(_) | Overwrite::Always => file.persist(&path),
    };
    match result {
        Ok(_) => Ok(()),
        Err(error) if error.error.kind() == io::ErrorKind::AlreadyExists => {
            Err(SaveError::WouldOverwrite)
        }
        Err(error) => Err(error.error.into()),
    }
}

/// Reads a preset, also returning its text to recognise later changes.
fn read(path: &Path) -> Result<(Preset, String), String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    let preset = Preset::from_toml(&text).map_err(|error| error.to_string())?;
    Ok((preset, text))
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
}

/// Finished work.
#[derive(Debug)]
pub enum Done {
    /// The player closed the dialog without choosing.
    Cancelled,
    /// The player chose where to save.
    SaveTo(PathBuf),
    /// A preset was read.
    Read(PathBuf, Result<(Preset, String), String>),
    /// A preset was written.
    Wrote(PathBuf, Result<(), SaveError>),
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
        text: String,
        overwrite: Overwrite,
    ) {
        self.run(ctx, move || {
            let result = write(&path, &text, &overwrite);
            Done::Wrote(path, result)
        });
    }

    /// Shows a native dialog. This must be called on the main thread, as some
    /// systems insist, but does not wait for the player.
    pub fn show(&mut self, ctx: &egui::Context, dialog: Dialog, window: &eframe::Frame) {
        let mut picker = rfd::AsyncFileDialog::new()
            .set_parent(window)
            .add_filter("Tonebench preset", &[EXTENSION]);
        if let Some(folder) = preset_folder() {
            // The dialog can only start in a folder that exists.
            if fs::create_dir_all(&folder).is_ok() {
                picker = picker.set_directory(folder);
            }
        }
        match dialog {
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

#[cfg(test)]
mod tests {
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

    #[test]
    fn never_replaces_a_file_the_player_did_not_mean() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("lead.toml");
        write(&path, "one", &Overwrite::Never).unwrap();
        for overwrite in [
            Overwrite::Never,
            Overwrite::IfUnchanged("something else".to_owned()),
        ] {
            let result = write(&path, "two", &overwrite);
            assert!(matches!(result, Err(SaveError::WouldOverwrite)));
            // Also checks that no temporary file stays behind.
            let expected = [("lead.toml".to_owned(), "one".to_owned())];
            assert_eq!(contents(folder.path()), expected);
        }
        write(&path, "two", &Overwrite::IfUnchanged("one".to_owned())).unwrap();
        write(&path, "three", &Overwrite::Always).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "three");
        fs::remove_file(&path).unwrap();
        write(&path, "four", &Overwrite::IfUnchanged("three".to_owned())).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "four");
    }

    #[test]
    fn creates_missing_folders() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a/b/clean.toml");
        write(&path, "x", &Overwrite::Never).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), "x");
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_keeps_the_old_file_and_links_survive() {
        use std::os::unix::fs::PermissionsExt as _;
        let folder = tempfile::tempdir().unwrap();
        let real = folder.path().join("real");
        fs::create_dir(&real).unwrap();
        let path = real.join("lead.toml");
        fs::write(&path, "old").unwrap();
        let link = folder.path().join("link.toml");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        write(&link, "new", &Overwrite::Always).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");

        fs::set_permissions(&real, fs::Permissions::from_mode(0o555)).unwrap();
        let result = write(&path, "newer", &Overwrite::Always);
        fs::set_permissions(&real, fs::Permissions::from_mode(0o755)).unwrap();
        // The superuser may write anywhere.
        if result.is_err() {
            assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        }
    }

    #[test]
    fn extension_is_added_without_eating_the_name() {
        for (chosen, saved) in [
            ("a/lead", "a/lead.toml"),
            ("a/lead v1.2", "a/lead v1.2.toml"),
            ("a/lead.TOML", "a/lead.TOML"),
        ] {
            assert_eq!(with_extension(chosen.into()), PathBuf::from(saved));
        }
    }
}
