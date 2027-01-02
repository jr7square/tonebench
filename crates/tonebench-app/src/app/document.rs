//! The preset being edited: opening, saving, and not losing work.
//!
//! Switching presets never asks a question, because it happens on stage. A
//! saved preset always sounds as it was saved, and edits that were not saved
//! are set aside in the library, from where they can be brought back.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{self, ViewportCommand};
use tonebench_captures::about_nam;
use tonebench_engine::{BlockId, Error, Preset};

use super::{
    Shell,
    audio_panel::AudioPanel,
    drawer::Goal,
    effects,
    files::{self, Dialog, Done, Overwrite, SaveError},
    library::{
        NoticeAction, bundle,
        folder::{Draft, display_name, safe_name, stem},
        models::{Gear, Model, Purpose, section_of},
        panel::Panel,
    },
    sentence,
    session::{Session, Snapshot},
};
use crate::gear::{self, Look, Stomp};

/// The preset being edited.
pub struct Document {
    /// Display name.
    pub name: String,
    /// Where it was last read or written.
    file: Option<SavedFile>,
    /// A write in progress.
    saving: Option<Save>,
    /// Whether to save once more after that, or after renaming.
    save_again: bool,
    /// Whether its file is being given another name.
    renaming: bool,
    /// What to do once saved.
    after_saving: Option<Leave>,
    /// What to do once these edits are on disk, being unsaved.
    leaving: Option<(Leave, Mark)>,
    /// The draft in the library that holds an older state of these edits.
    pub(super) draft: Option<u64>,
    /// Work the player agreed to lose, while choosing what to open instead.
    given_up: Option<Mark>,
    /// Whether closing the window has been cleared.
    closing: bool,
}

/// The state of the session, to tell later whether it is still the same.
type Mark = Snapshot;

#[derive(Clone)]
struct SavedFile {
    path: PathBuf,
    /// What the file held then, to notice changes by someone else.
    text: String,
}

/// A preset to write.
pub struct Save {
    /// Tells the answer from those to earlier saves.
    ticket: u64,
    /// The file, or nothing to have the library find a name for a new one.
    path: Option<PathBuf>,
    preset: Preset,
    mark: Mark,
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
    /// The file.
    pub path: PathBuf,
    /// What it holds.
    pub text: String,
    /// The same, understood.
    pub preset: Preset,
}

/// Something whose name is already in use by a file.
pub enum Replacing {
    /// Saving the preset being edited.
    Save(Save),
    /// Exporting a preset to this file.
    Export(PathBuf, Preset),
}

impl Replacing {
    /// Name of the file.
    pub fn file_name(&self) -> String {
        let path = match self {
            Self::Save(save) => save.path.as_deref(),
            Self::Export(path, _) => Some(path.as_path()),
        };
        path.map(stem).unwrap_or_default()
    }
}

/// A dialog in front of everything.
pub enum Popup {
    /// Keyboard shortcuts.
    Help,
    /// Audio settings.
    Audio(AudioPanel),
    /// MIDI input and control mappings.
    Midi,
    /// The presets.
    Library(Panel),
    /// There is unsaved work.
    Unsaved(Leave),
    /// The window would close, but unsaved work cannot be kept for this reason.
    Unkept(Leave, String),
    /// A file would be replaced.
    Overwrite(Replacing),
    /// An amp or cabinet that these presets use would be removed.
    RemoveModel(Arc<Model>, Vec<String>),
}

impl Default for Document {
    fn default() -> Self {
        Self {
            name: "Untitled".to_owned(),
            file: None,
            saving: None,
            save_again: false,
            renaming: false,
            after_saving: None,
            leaving: None,
            draft: None,
            given_up: None,
            closing: false,
        }
    }
}

impl Document {
    /// The file, if there is one.
    pub fn path(&self) -> Option<&Path> {
        self.file.as_ref().map(|file| file.path.as_path())
    }

    /// The file that will be shown next, or else the current one.
    pub fn next_path(&self) -> Option<&Path> {
        match &self.after_saving {
            Some(Leave::Load(loaded)) => Some(&loaded.path),
            _ => self.path(),
        }
    }

    /// Notes that the file is about to get another name.
    pub fn start_renaming(&mut self) {
        self.renaming = true;
    }

    /// What these edits belong to.
    pub(super) fn of_draft(draft: &Draft) -> Self {
        let name = &draft.preset.name;
        match (&draft.source, &draft.text) {
            (Some(path), Some(text)) => Self::saved(name, path.clone(), text.clone()),
            _ => Self {
                name: name.clone(),
                ..Self::default()
            },
        }
    }

    /// The chain with what it belongs to.
    pub(super) fn to_draft(&self, session: &Session) -> Draft {
        Draft {
            // The format has no way to write other paths.
            source: (self.path())
                .filter(|path| path.to_str().is_some())
                .map(Path::to_owned),
            text: self.file.as_ref().map(|file| file.text.clone()),
            preset: session.preset(&self.name),
        }
    }

    /// Stops waiting for answers that can no longer come, because what was asked is
    /// gone.
    pub fn forget_answers(&mut self) {
        let old = std::mem::take(self);
        *self = Self {
            name: old.name,
            file: old.file,
            draft: old.draft,
            ..Self::default()
        };
    }

    fn saved(name: &str, path: PathBuf, text: String) -> Self {
        Self {
            name: display_name(name).unwrap_or_else(|| stem(&path)),
            file: Some(SavedFile { path, text }),
            ..Self::default()
        }
    }
}

/// Loads edits, and knows afterwards how they differ from what was saved.
pub(super) fn load_draft(session: &mut Session, draft: &Draft) -> Result<(), Error> {
    // Compare with what was saved, not with the edits.
    let saved = draft
        .text
        .as_ref()
        .and_then(|text| Preset::from_toml(text).ok());
    let mark = match saved {
        Some(saved) if session.load(&saved).is_ok() => session.snapshot().clone(),
        _ => Mark::default(),
    };
    session.load(&draft.preset)?;
    session.mark_saved(mark);
    Ok(())
}

impl Shell {
    fn mark(&self) -> Mark {
        self.session.snapshot().clone()
    }

    /// Saves to the current file, or asks for a name.
    pub(super) fn save(&mut self, ctx: &egui::Context) {
        self.finish_tapping();
        if self.document.saving.is_some() || self.document.renaming {
            self.document.save_again = true;
            return;
        }
        match &self.document.file {
            Some(file) => {
                let (path, expected) = (file.path.clone(), file.text.clone());
                let preset = self.session.preset(&self.document.name);
                self.write(Some(path), preset, Overwrite::IfUnchanged(expected));
            }
            None => self.save_as(ctx),
        }
    }

    /// Asks for a name to save under.
    pub(super) fn save_as(&mut self, ctx: &egui::Context) {
        self.finish_tapping();
        if self.files.library().is_some() {
            self.popup = Some(Popup::Library(self.naming_panel()));
        } else if self.dialog_free(ctx) {
            let name = safe_name(&self.document.name);
            self.dialog = Some(Dialog::Save { name });
        } else {
            self.document.after_saving = None;
        }
    }

    /// Saves as a new preset in the library.
    pub(super) fn save_new(&mut self, name: &str) {
        let preset = self.session.preset(name);
        self.write(None, preset, Overwrite::Never);
    }

    fn write(&mut self, path: Option<PathBuf>, preset: Preset, overwrite: Overwrite) {
        let save = Save {
            ticket: self.library.ticket(),
            path,
            preset,
            mark: self.mark(),
        };
        self.start_writing(save, overwrite);
    }

    fn start_writing(&mut self, save: Save, overwrite: Overwrite) {
        let (ticket, preset) = (save.ticket, save.preset.clone());
        match save.path.clone() {
            Some(path) => self.files.write(ticket, path, preset, overwrite),
            None => self.files.with_library(move |folder| {
                let mut preset = preset;
                bundle::note_contents(&mut preset);
                Done::Wrote(ticket, folder.add(&preset))
            }),
        }
        self.document.saving = Some(save);
    }

    /// Replaces the file after the player has agreed to it.
    pub(super) fn overwrite(&mut self, ctx: &egui::Context, replacing: Replacing) {
        match replacing {
            Replacing::Save(save) => self.start_writing(save, Overwrite::Always),
            Replacing::Export(path, preset) => self.export(ctx, path, preset, true),
        }
    }

    /// Whether a dialog can be shown; tells the player if not.
    pub(super) fn dialog_free(&mut self, ctx: &egui::Context) -> bool {
        let free = !self.files.is_asking() && self.dialog.is_none();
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

    /// Replaces the chain. Asks first if unsaved work would be lost, or if the
    /// window would close.
    pub(super) fn leave(&mut self, ctx: &egui::Context, leave: Leave) {
        // A tapped tempo belongs to the preset it was tapped for.
        self.finish_tapping();
        let saving = self.document.saving.as_ref();
        if saving.is_some_and(|save| save.mark == *self.session.snapshot()) {
            // Almost saved, so there is nothing to ask or to set aside.
            self.document.after_saving = Some(leave);
            return;
        }
        let closing = matches!(leave, Leave::Quit | Leave::Restart);
        if self.session.is_modified() && (closing || self.files.library().is_none()) {
            self.popup = Some(Popup::Unsaved(leave));
        } else {
            self.leave_anyway(ctx, leave);
        }
    }

    /// Replaces the chain. Unsaved work is set aside if there is a library, and
    /// given up otherwise.
    pub(super) fn leave_anyway(&mut self, ctx: &egui::Context, leave: Leave) {
        match leave {
            Leave::New => {
                // An empty preset can always be loaded.
                let empty = Preset::new("", Vec::new());
                let _ = self.replace_chain(ctx, &empty, Document::default());
            }
            Leave::Open => {
                if self.dialog_free(ctx) {
                    self.document.given_up = Some(self.mark());
                    self.dialog = Some(Dialog::Open);
                }
            }
            Leave::Load(loaded) => {
                self.load(ctx, *loaded);
            }
            Leave::Quit | Leave::Restart => {
                if let Some(draft) = self.unsaved() {
                    // Nobody could be told any more if that did not work.
                    self.document.leaving = Some((leave, self.mark()));
                    self.keep_last(draft, self.document.draft);
                } else {
                    self.stop_guarding();
                    self.close(ctx, &leave);
                }
            }
        }
        ctx.request_repaint();
    }

    /// Closes the window now that the edits are on disk, or asks what to do if
    /// they are not.
    pub(super) fn last_kept(&mut self, ctx: &egui::Context, id: u64, result: Result<(), String>) {
        let Some((leave, mark)) = self.document.leaving.take() else {
            return;
        };
        match result {
            Ok(()) => {
                self.document.draft = Some(id);
                if mark == *self.session.snapshot() {
                    self.stop_guarding();
                    self.close(ctx, &leave);
                } else {
                    // Work went on in the meantime.
                    self.leave(ctx, leave);
                }
            }
            Err(error) => self.popup = Some(Popup::Unkept(leave, error)),
        }
    }

    /// Closes the window although unsaved work cannot be kept.
    pub(super) fn close_anyway(&mut self, ctx: &egui::Context, leave: &Leave) {
        if let Some(draft) = self.unsaved() {
            self.files.with_library(move |folder| {
                folder.keep_live(&draft);
                Done::Nothing
            });
        }
        self.close(ctx, leave);
    }

    fn close(&mut self, ctx: &egui::Context, leave: &Leave) {
        self.document.closing = true;
        self.restarting = matches!(leave, Leave::Restart);
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn load(&mut self, ctx: &egui::Context, loaded: Loaded) {
        let Loaded { path, text, preset } = loaded;
        let name = stem(&path);
        let document = Document::saved(&preset.name, path, text);
        if let Err(error) = self.replace_chain(ctx, &preset, document) {
            self.notify(ctx, format!("Cannot open {name}. {}", sentence(&error)));
            return;
        }
        self.drawer = None;
    }

    /// Puts another chain on the board and sets unsaved work aside. Nothing
    /// changes on error.
    fn replace_chain(
        &mut self,
        ctx: &egui::Context,
        preset: &Preset,
        document: Document,
    ) -> Result<(), Error> {
        let unsaved = self.unsaved();
        let gone = self.session.load(preset)?;
        let old = std::mem::replace(&mut self.document, document);
        // There is only room for one message.
        let gone = (!gone.is_empty())
            .then(|| format!("Opened without {}, no longer in Tonebench", gone.join(", ")));
        if let Some(draft) = unsaved {
            let id = self.set_aside(draft, old.draft);
            let kept = format!("Your edits to {} were kept", old.name);
            let text = gone.map_or(kept.clone(), |gone| format!("{gone}. {kept}"));
            self.notify_with(ctx, text, NoticeAction::BringBack(id));
        } else if let Some(gone) = gone {
            self.notify(ctx, gone);
        }
        self.selected = None;
        self.editing = None;
        self.renaming_snapshot = None;
        if matches!(
            self.midi.learning,
            Some(super::midi::LearnTarget::BlockBypass(_))
        ) {
            self.midi.learning = None;
        }
        Ok(())
    }

    /// The chain, if switching away from it now would lose something.
    pub(super) fn unsaved(&self) -> Option<Draft> {
        let worth_keeping = self.files.library().is_some()
            && self.session.is_modified()
            && !self.session.chain().is_empty();
        worth_keeping.then(|| self.document.to_draft(&self.session))
    }

    /// Goes on with edits that were set aside.
    pub(super) fn resume(&mut self, ctx: &egui::Context, id: u64, draft: &Draft) {
        let document = Document::of_draft(draft);
        if let Err(error) = self.replace_chain(ctx, &draft.preset, document) {
            self.notify(ctx, format!("Cannot bring back the edits. {error}"));
            return;
        }
        self.drawer = None;
        self.document.draft = Some(id);
        // It has just worked.
        let _ = load_draft(&mut self.session, draft);
    }

    /// Stops the window from closing while there is unsaved work.
    pub(super) fn guard_closing(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        if !asked || self.document.closing {
            return;
        }
        if self.session.is_modified() {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            self.leave(ctx, Leave::Quit);
        } else {
            // The copy may be from before the last save.
            self.stop_guarding();
        }
    }

    /// Whether the window is about to close.
    pub(super) fn is_closing(&self) -> bool {
        self.document.closing
    }

    pub(super) fn poll_files(&mut self, ctx: &egui::Context) {
        while let Some(done) = self.files.poll() {
            match done {
                Done::Nothing => {}
                Done::Recognised(file, look) => self.stage.set_look(file, look),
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
                    let preset = self.session.preset(&stem(&path));
                    self.write(Some(path), preset, overwrite);
                }
                Done::Chosen(files, stomp, purpose) => {
                    let files = files.into_iter().map(|file| (file, stomp, purpose));
                    self.add_models(ctx, files.collect());
                }
                Done::OpenFrom(path) => self.files.read(path),
                Done::Read(path, Ok((preset, text))) => {
                    let loaded = Loaded { path, text, preset };
                    let agreed = self.document.given_up.take();
                    if agreed.is_some_and(|mark| mark == *self.session.snapshot()) {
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
                Done::Wrote(ticket, result) => self.finish_saving(ctx, ticket, result),
                Done::Renamed { from, name, result } => {
                    self.finish_renaming(ctx, &from, name, result);
                }
                done => self.library_done(ctx, done),
            }
        }
        if self.files.take_crash() {
            self.abandon_work(ctx);
        }
    }

    /// Stops waiting for answers after something crashed, so that everything can
    /// be tried again.
    fn abandon_work(&mut self, ctx: &egui::Context) {
        let document = &mut self.document;
        let again = std::mem::take(&mut document.save_again);
        let unsaved = document.saving.take().is_some() || again;
        document.renaming = false;
        document.after_saving = None;
        document.leaving = None;
        self.abandon_library_work();
        let text = if unsaved {
            "Not saved, because something went wrong in Tonebench. Please try again."
        } else {
            "Something went wrong in Tonebench and was not finished"
        };
        self.notify(ctx, text.to_owned());
    }

    /// Shows the amps or cabinets that a block could be instead, if it is one.
    pub(super) fn choose_model(&mut self, id: BlockId) {
        let block = self.session.block(id);
        if block.is_some_and(|block| effects::file_need(block.effect).is_some()) {
            self.toggle_drawer(Goal::Swap(id));
        }
    }

    /// Finds out what the gear in new captures looks like.
    pub(super) fn recognise_captures(&mut self, ctx: &egui::Context) {
        for file in self.stage.unknown_captures(self.session.chain()) {
            self.files.alongside(ctx, move || {
                // A capture that cannot be read may still have a telling name.
                let effect = effects::for_file(&file.path);
                let is_capture = effect.is_some_and(|effect| effect.id == "nam");
                let about = is_capture.then(|| about_nam(&file.path).ok()).flatten();
                let about = about.unwrap_or_default();
                let kind = effect.map(|effect| section_of(effect, &file.path, &about));
                let look = kind.and_then(|kind| gear::recognise(&file.path, &about, kind));
                Done::Recognised(file, look)
            });
        }
    }

    /// Puts other gear in the place of a block, in one undo step.
    pub(super) fn swap(&mut self, ctx: &egui::Context, id: BlockId, gear: &Gear) {
        self.session.commit();
        self.session.replace(id, gear.effect);
        self.use_file_of(id, gear);
        self.session.commit();
        ctx.request_repaint();
    }

    /// Has a block play the file of `gear`, if that has one.
    pub(super) fn use_file_of(&mut self, id: BlockId, gear: &Gear) {
        let Some(file) = &gear.file else {
            return;
        };
        let was_pedal = (self.model_of(id)).is_some_and(|model| Stomp::of(model.kind).is_some());
        let is_pedal = matches!(gear.look, Some(Look::Pedal(_)));
        if is_pedal != was_pedal {
            // Amps are made equally loud. But how loud a pedal is decides how hard it
            // drives what follows, and is part of how it was set for the capture.
            let mut params = gear.effect.params.iter();
            if let Some(param) = params.position(|spec| spec.id == "normalize") {
                self.session
                    .set_value(id, param, f32::from(u8::from(!is_pedal)));
            }
        }
        self.session.set_file(id, file);
        let chosen = self.session.block(id).and_then(|block| block.file.clone());
        if let Some(chosen) = chosen
            && gear.look.is_some()
        {
            // Known already, so it need not look like something else at first.
            self.stage.set_look(chosen, gear.look);
        }
    }

    /// The next file is probably near this one.
    pub(super) fn remember_folder(&mut self, path: &Path) {
        // Settings have no way to write other paths.
        let folder = path.parent().filter(|folder| folder.to_str().is_some());
        let folder = folder.map(Path::to_owned);
        if folder.is_some() && folder != self.store.settings.files {
            self.store.settings.files = folder;
            self.store.save();
        }
    }

    /// Takes in files dragged from elsewhere: presets are opened, and amps and
    /// cabinets go to the block under the pointer or into a new one.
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
        let mut models = Vec::new();
        for path in paths {
            if files::is_preset(path) {
                self.open(ctx, path.to_owned());
                return;
            }
            let effect = effects::for_file(path);
            let under_pointer = pointer.and_then(|at| {
                let mut blocks = self.session.chain().iter();
                let block = blocks.find(|block| {
                    let rect = self.stage.block_rect(block.id);
                    rect.is_some_and(|rect| rect.contains(at))
                })?;
                (block.effect.id == effect?.id).then_some(block.id)
            });
            let purpose = under_pointer.map_or(Purpose::Board, Purpose::Block);
            // It takes the place of a pedal of the same kind.
            let model = under_pointer.and_then(|id| self.model_of(id));
            let stomp = model.and_then(|model| Stomp::of(model.kind));
            models.push((path.to_owned(), stomp, purpose));
        }
        self.add_models(ctx, models);
    }

    fn finish_saving(
        &mut self,
        ctx: &egui::Context,
        ticket: u64,
        result: Result<(PathBuf, String), SaveError>,
    ) {
        let saving = self.document.saving.take_if(|save| save.ticket == ticket);
        let Some(save) = saving else {
            // Another chain is on the board by now. The edits were set aside
            // when that happened, so nothing is lost.
            if let Err(error) = result {
                self.notify(ctx, format!("Not saved. {}", sentence(&error)));
            }
            return;
        };
        let again = std::mem::take(&mut self.document.save_again);
        match result {
            Ok((path, text)) => {
                self.session.mark_saved(save.mark);
                self.document.name = save.preset.name;
                self.document.file = Some(SavedFile { path, text });
                if let Some(draft) = self.document.draft.take() {
                    self.forget(draft);
                }
                if again && self.session.is_modified() {
                    self.save(ctx);
                } else if let Some(leave) = self.document.after_saving.take() {
                    self.leave(ctx, leave);
                }
            }
            Err(SaveError::WouldOverwrite) => {
                self.popup = Some(Popup::Overwrite(Replacing::Save(save)));
            }
            Err(error) => {
                self.document.after_saving = None;
                self.notify(ctx, format!("Not saved. {}", sentence(&error)));
            }
        }
    }

    fn finish_renaming(
        &mut self,
        ctx: &egui::Context,
        from: &Path,
        name: String,
        result: Result<(PathBuf, String), SaveError>,
    ) {
        let is_current = self.document.path() == Some(from);
        match result {
            Ok((path, text)) => {
                self.library_renamed(from, &path);
                if is_current {
                    self.document.name = name;
                    self.document.file = Some(SavedFile { path, text });
                }
            }
            Err(error) => self.notify(ctx, format!("Not renamed. {}", sentence(&error))),
        }
        if is_current {
            self.document.renaming = false;
            if std::mem::take(&mut self.document.save_again) {
                self.save(ctx);
            }
        }
    }

    /// Writes a copy of a preset for use elsewhere.
    pub(super) fn export(
        &mut self,
        ctx: &egui::Context,
        path: PathBuf,
        preset: Preset,
        replace: bool,
    ) {
        self.files.alongside(ctx, move || {
            let result = bundle::export(&path, &preset, replace);
            Done::Exported(path, preset, result)
        });
    }
}
