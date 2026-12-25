//! Presets: opening, saving, and not losing work.

use std::path::{Path, PathBuf};

use eframe::egui::{self, ViewportCommand};
use tonebench_engine::Preset;

use super::{
    Shell,
    audio_panel::AudioPanel,
    files::{Dialog, Done, Overwrite, SaveError},
    sentence,
    session::Block,
};

/// The preset being edited.
pub struct Document {
    /// Display name.
    pub name: String,
    /// Where it was last read or written.
    file: Option<SavedFile>,
    /// A write in progress.
    saving: Option<Save>,
    /// What to do once saved.
    after_saving: Option<Leave>,
    /// Work the player agreed to lose, while choosing what to open instead.
    given_up: Option<Vec<Block>>,
    /// Whether closing the window has been cleared.
    closing: bool,
}

struct SavedFile {
    path: PathBuf,
    /// What the file held then, to notice changes by someone else.
    text: String,
}

/// A preset to write.
pub struct Save {
    path: PathBuf,
    name: String,
    text: String,
    chain: Vec<Block>,
}

impl Save {
    /// Name of the file.
    pub fn file_name(&self) -> String {
        stem(&self.path)
    }
}

/// Something that replaces the current chain.
pub enum Leave {
    /// Start an empty preset.
    New,
    /// Choose a preset to open.
    Open,
    /// Show a preset that has been read.
    Load(Box<Loaded>),
    /// Close the window.
    Quit,
    /// Close the window and start again.
    Restart,
}

/// A preset that has been read from a file.
pub struct Loaded {
    path: PathBuf,
    text: String,
    preset: Preset,
}

/// A dialog in front of everything.
pub enum Popup {
    /// Keyboard shortcuts.
    Help,
    /// Audio settings.
    Audio(AudioPanel),
    /// There is unsaved work.
    Unsaved(Leave),
    /// Saving would replace a file.
    Overwrite(Save),
}

impl Default for Document {
    fn default() -> Self {
        Self {
            name: "Untitled".to_owned(),
            file: None,
            saving: None,
            after_saving: None,
            given_up: None,
            closing: false,
        }
    }
}

fn stem(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default()
}

impl Document {
    /// The file, if there is one.
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }
}

impl Shell {
    /// Saves to the current file, or asks for one.
    pub(super) fn save(&mut self, ctx: &egui::Context) {
        match &self.document.file {
            Some(file) => {
                let (path, expected) = (file.path.clone(), file.text.clone());
                let name = self.document.name.clone();
                self.write_to(ctx, path, name, Overwrite::IfUnchanged(expected));
            }
            None => self.save_as(ctx),
        }
    }

    /// Asks where to save.
    pub(super) fn save_as(&mut self, ctx: &egui::Context) {
        if self.files_free(ctx) {
            // Characters that some file systems do not allow.
            let name = self
                .document
                .name
                .replace(['/', '\\', ':', '*', '?', '"', '<', '>', '|'], "-");
            self.dialog = Some(Dialog::Save { name });
        } else {
            self.document.after_saving = None;
        }
    }

    fn write_to(&mut self, ctx: &egui::Context, path: PathBuf, name: String, overwrite: Overwrite) {
        if !self.files_free(ctx) {
            self.document.after_saving = None;
            return;
        }
        match self.session.preset(&name).to_toml() {
            Ok(text) => {
                let chain = self.session.chain().to_vec();
                self.start_writing(
                    ctx,
                    Save {
                        path,
                        name,
                        text,
                        chain,
                    },
                    overwrite,
                );
            }
            Err(error) => self.saving_failed(ctx, &error),
        }
    }

    fn start_writing(&mut self, ctx: &egui::Context, save: Save, overwrite: Overwrite) {
        self.files
            .write(ctx, save.path.clone(), save.text.clone(), overwrite);
        self.document.saving = Some(save);
    }

    /// Replaces the file after the player has agreed to it.
    pub(super) fn overwrite(&mut self, ctx: &egui::Context, save: Save) {
        if self.files_free(ctx) {
            self.start_writing(ctx, save, Overwrite::Always);
        }
    }

    fn saving_failed(&mut self, ctx: &egui::Context, error: &dyn std::fmt::Display) {
        self.document.after_saving = None;
        self.notify(ctx, format!("Not saved. {}", sentence(error)));
    }

    /// Whether a file operation can start; tells the player if not.
    fn files_free(&mut self, ctx: &egui::Context) -> bool {
        let free = !self.files.is_busy() && self.dialog.is_none();
        if !free {
            self.notify(ctx, "Finish the open file dialog first".to_owned());
        }
        free
    }

    /// Abandons whatever was waiting for a save.
    pub(super) fn stay(&mut self) {
        self.document.after_saving = None;
    }

    /// Saves, then leaves if that worked.
    pub(super) fn save_and_leave(&mut self, ctx: &egui::Context, leave: Leave) {
        self.document.after_saving = Some(leave);
        self.save(ctx);
    }

    /// Replaces the chain, asking first if there is unsaved work.
    pub(super) fn leave(&mut self, ctx: &egui::Context, leave: Leave) {
        if self.session.is_modified() {
            self.popup = Some(Popup::Unsaved(leave));
        } else {
            self.leave_anyway(ctx, leave);
        }
    }

    /// Replaces the chain and gives up unsaved work.
    pub(super) fn leave_anyway(&mut self, ctx: &egui::Context, leave: Leave) {
        match leave {
            Leave::New => {
                if self.session.load(&Preset::new("", Vec::new())).is_ok() {
                    self.document = Document::default();
                    self.selected = None;
                    self.editing = None;
                }
            }
            Leave::Open => {
                if self.files_free(ctx) {
                    self.document.given_up = Some(self.session.chain().to_vec());
                    self.dialog = Some(Dialog::Open);
                }
            }
            Leave::Load(loaded) => self.load(ctx, *loaded),
            Leave::Quit | Leave::Restart => {
                self.document.closing = true;
                self.restarting = matches!(leave, Leave::Restart);
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
        ctx.request_repaint();
    }

    fn load(&mut self, ctx: &egui::Context, loaded: Loaded) {
        let Loaded { path, text, preset } = loaded;
        if let Err(error) = self.session.load(&preset) {
            let name = stem(&path);
            self.notify(ctx, format!("Cannot open {name}. {}", sentence(&error)));
            return;
        }
        let name = if preset.name.trim().is_empty() {
            stem(&path)
        } else {
            preset.name
        };
        self.document = Document {
            name,
            file: Some(SavedFile { path, text }),
            ..Document::default()
        };
        self.selected = None;
        self.editing = None;
        self.drawer = None;
    }

    /// Stops the window from closing while there is unsaved work.
    pub(super) fn guard_closing(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        if asked && !self.document.closing && self.session.is_modified() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.popup = Some(Popup::Unsaved(Leave::Quit));
        }
    }

    pub(super) fn poll_files(&mut self, ctx: &egui::Context) {
        while let Some(done) = self.files.poll() {
            match done {
                Done::Cancelled => {
                    self.document.after_saving = None;
                    self.document.given_up = None;
                }
                Done::SaveTo(path) => {
                    // The dialog may not have asked about replacing a file, as
                    // the extension is added afterwards and some systems never
                    // do. Only the preset's own file needs no question.
                    let overwrite = match &self.document.file {
                        Some(file) if file.path == path => {
                            Overwrite::IfUnchanged(file.text.clone())
                        }
                        _ => Overwrite::Never,
                    };
                    let name = stem(&path);
                    self.write_to(ctx, path, name, overwrite);
                }
                Done::Read(path, Ok((preset, text))) => {
                    let loaded = Loaded { path, text, preset };
                    let agreed = self.document.given_up.take();
                    if agreed.is_some_and(|chain| chain == self.session.chain()) {
                        self.load(ctx, loaded);
                    } else {
                        // Work went on while the file was being chosen.
                        self.leave(ctx, Leave::Load(Box::new(loaded)));
                    }
                }
                Done::Read(path, Err(error)) => {
                    let name = stem(&path);
                    self.notify(ctx, format!("Cannot open {name}. {}", sentence(&error)));
                }
                Done::Wrote(_, result) => self.finish_saving(ctx, result),
            }
        }
    }

    fn finish_saving(&mut self, ctx: &egui::Context, result: Result<(), SaveError>) {
        let Some(save) = self.document.saving.take() else {
            return;
        };
        match result {
            Ok(()) => {
                self.session.mark_saved(save.chain);
                self.document.name = save.name;
                self.document.file = Some(SavedFile {
                    path: save.path,
                    text: save.text,
                });
                if let Some(leave) = self.document.after_saving.take() {
                    self.leave(ctx, leave);
                }
            }
            Err(SaveError::WouldOverwrite) => self.popup = Some(Popup::Overwrite(save)),
            Err(SaveError::Io(error)) => self.saving_failed(ctx, &error),
        }
    }
}
