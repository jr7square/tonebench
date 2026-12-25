//! Presets: opening, saving, and not losing work.

use std::path::{Path, PathBuf};

use eframe::egui::{self, ViewportCommand};
use tonebench_engine::{BlockId, Preset};

use super::{
    Shell,
    audio_panel::AudioPanel,
    effects,
    files::{Dialog, Done, Overwrite, SaveError},
    sentence,
    session::Snapshot,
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
    given_up: Option<Snapshot>,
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
    preset: Preset,
    snapshot: Snapshot,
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
        let save = Save {
            path,
            preset: self.session.preset(&name),
            snapshot: self.session.snapshot().clone(),
        };
        self.start_writing(ctx, save, overwrite);
    }

    fn start_writing(&mut self, ctx: &egui::Context, save: Save, overwrite: Overwrite) {
        self.files
            .write(ctx, save.path.clone(), save.preset.clone(), overwrite);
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
                    self.document.given_up = Some(self.session.snapshot().clone());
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
                Done::Picked(id, path) => self.use_file(ctx, id, &path),
                Done::Read(path, Ok((preset, text))) => {
                    let loaded = Loaded { path, text, preset };
                    let agreed = self.document.given_up.take();
                    if agreed.as_ref() == Some(self.session.snapshot()) {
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
                Done::Wrote(result) => self.finish_saving(ctx, result),
            }
        }
    }

    /// Asks for the file of a block that needs one.
    pub(super) fn choose_file(&mut self, ctx: &egui::Context, id: BlockId) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let Some(need) = effects::file_need(block.effect) else {
            return;
        };
        let folder = match &block.file {
            Some(file) => file.path.parent().map(Path::to_owned),
            None => self.store.settings.files.clone(),
        };
        if self.files_free(ctx) {
            self.dialog = Some(Dialog::Pick { id, need, folder });
        }
    }

    pub(super) fn use_file(&mut self, ctx: &egui::Context, id: BlockId, path: &Path) {
        self.session.commit();
        self.session.set_file(id, path);
        self.session.commit();
        self.remember_folder(path);
        ctx.request_repaint();
    }

    /// The next file is probably near this one.
    pub(super) fn remember_folder(&mut self, path: &Path) {
        let folder = path.parent().map(Path::to_owned);
        if folder != self.store.settings.files {
            self.store.settings.files = folder;
            self.store.save();
        }
    }

    /// Takes in files dragged from elsewhere: presets are opened, and
    /// captures go to the pedal under the pointer or into a new one.
    pub(super) fn take_dropped_files(&mut self, ctx: &egui::Context) {
        let dropped = ctx.input(|i| i.raw.dropped_files.clone());
        self.take_files(ctx, dropped.iter().map(|file| file.path()));
    }

    pub(super) fn take_files<'a>(
        &mut self,
        ctx: &egui::Context,
        paths: impl Iterator<Item = &'a Path>,
    ) {
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        for path in paths {
            if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
            {
                if self.files_free(ctx) {
                    self.files.read(ctx, path.to_owned());
                }
                return;
            }
            let Some(effect) = effects::for_file(path) else {
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                self.notify(ctx, format!("{name} is not a capture, cabinet or preset"));
                continue;
            };
            let under_pointer = pointer.and_then(|at| {
                let mut blocks = self.session.chain().iter();
                let block = blocks.find(|block| {
                    let rect = self.stage.block_rect(block.id);
                    rect.is_some_and(|rect| rect.contains(at))
                })?;
                (block.effect.id == effect.id).then_some(block.id)
            });
            match under_pointer {
                Some(id) => self.use_file(ctx, id, path),
                None => self.add_after_selection(ctx, effect, Some(path)),
            }
        }
    }

    fn finish_saving(&mut self, ctx: &egui::Context, result: Result<String, SaveError>) {
        let Some(save) = self.document.saving.take() else {
            return;
        };
        match result {
            Ok(text) => {
                self.session.mark_saved(save.snapshot);
                self.document.name = save.preset.name;
                self.document.file = Some(SavedFile {
                    path: save.path,
                    text,
                });
                if let Some(leave) = self.document.after_saving.take() {
                    self.leave(ctx, leave);
                }
            }
            Err(SaveError::WouldOverwrite) => self.popup = Some(Popup::Overwrite(save)),
            Err(error) => self.saving_failed(ctx, &error),
        }
    }
}
