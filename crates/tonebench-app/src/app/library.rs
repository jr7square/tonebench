//! The preset library: stepping through presets, the set list, and unsaved
//! edits.
//!
//! [`folder`] keeps it on disk, [`panel`] shows it, and [`bundle`] packs presets
//! to be used elsewhere. [`models`] has the amps and cabinets.

pub mod bundle;
pub mod folder;
pub mod models;
pub mod panel;
pub mod starter;
#[cfg(test)]
mod tests;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui;

use self::{
    folder::{Draft, Entry, Kept, Listing},
    models::Model,
};
use super::{
    Shell,
    document::{Leave, Loaded, Popup, Replacing},
    files::{Dialog, Done, SaveError},
    sentence,
};

/// Least time between copies of the edited chain, in seconds. This is how much
/// work a crash can cost.
const GUARD_SECONDS: f64 = 1.0;

/// What the button in a message does.
#[derive(Clone, Debug)]
pub enum NoticeAction {
    /// Goes on with edits that were set aside.
    BringBack(u64),
    /// Puts a deleted preset back.
    PutBack(PathBuf),
    /// Puts a deleted amp or cabinet back.
    PutBackModel(PathBuf),
    /// Keeps edits that were dropped.
    Keep(Arc<Draft>),
    /// Makes the delays follow the tempo.
    FollowTempo,
}

impl NoticeAction {
    /// Text for the button.
    #[must_use]
    pub fn label(&self) -> &'static str {
        match self {
            Self::BringBack(_) => "Bring back",
            Self::PutBack(_) | Self::PutBackModel(_) => "Put back",
            Self::Keep(_) => "Keep them",
            Self::FollowTempo => "Follow the tempo",
        }
    }
}

/// What the interface knows about the library.
#[derive(Default)]
pub struct Library {
    listing: Listing,
    /// Whether the library has been looked at yet.
    listed: bool,
    /// Amps and cabinets by name, once they have been looked at.
    pub(super) models: Option<Arc<[Arc<Model>]>>,
    /// How many times models are being added right now.
    pub(super) adding: usize,
    /// Edits set aside since the start, so that they are safe even if the disk
    /// is not.
    drafts: Vec<Arc<Kept>>,
    /// Drafts that have been dropped, though they may still be listed.
    dropped: HashSet<u64>,
    last_draft: u64,
    tickets: u64,
    /// Whether a preset was asked for before anything could be recovered.
    pub(super) opened: bool,
    /// The copy of the edited chain on disk, for after a crash.
    guarded: Option<Draft>,
    guarding: bool,
    /// Whether the player knows that there can be no such copy.
    unguarded: bool,
    guard_at: f64,
    /// The preset being exported, until the player has chosen where to.
    exporting: Option<PathBuf>,
}

impl Library {
    /// A number for telling an answer from others.
    pub fn ticket(&mut self) -> u64 {
        self.tickets += 1;
        self.tickets
    }

    /// The preset in this file.
    fn entry(&self, path: &Path) -> Option<&Arc<Entry>> {
        self.listing.presets.iter().find(|entry| entry.path == path)
    }

    /// Unsaved edits, latest first.
    fn drafts(&self) -> Vec<Arc<Kept>> {
        let mut drafts = self.drafts.clone();
        let here: HashSet<u64> = drafts.iter().map(|kept| kept.id).collect();
        let others = self.listing.drafts.iter();
        drafts.extend(others.filter(|kept| !here.contains(&kept.id)).cloned());
        drafts.retain(|kept| !self.dropped.contains(&kept.id));
        drafts.sort_by_key(|kept| std::cmp::Reverse(kept.id));
        drafts
    }

    /// Display names of all presets.
    pub(super) fn preset_names(&self) -> Vec<String> {
        let presets = self.listing.presets.iter();
        presets.map(|entry| entry.name.clone()).collect()
    }

    /// Presets in the set list, in its order.
    fn set_list(&self, files: &[String]) -> Vec<Arc<Entry>> {
        let find = |file: &String| {
            let mut presets = self.listing.presets.iter();
            let is_it = |entry: &&Arc<Entry>| {
                let name = entry.path.file_name();
                name.is_some_and(|name| name.to_string_lossy() == *file)
            };
            presets.find(is_it).cloned()
        };
        files.iter().filter_map(find).collect()
    }
}

impl Shell {
    /// Shows or hides the library, or asks for a file if there is none.
    pub(super) fn toggle_library(&mut self, ctx: &egui::Context) {
        if self.files.library().is_some() {
            self.popup = Some(Popup::Library(self.library_panel()));
        } else {
            self.leave(ctx, Leave::Open);
        }
    }

    /// Goes to the next or previous preset of the set list, or of all presets
    /// if the set list is empty. After the last comes the first. Presets that
    /// cannot be opened are passed over, as there may be no time to look into
    /// it now.
    pub(super) fn step_preset(&mut self, ctx: &egui::Context, step: isize) {
        let mut presets = self.library.set_list(&self.store.settings.set_list);
        if presets.is_empty() {
            presets.clone_from(&self.library.listing.presets);
        }
        let current = self.document.next_path().map(Path::to_owned);
        let count = presets.len();
        let here = presets
            .iter()
            .position(|entry| Some(&entry.path) == current.as_ref());
        let first = match here {
            Some(index) => index.checked_add_signed(step),
            None if step > 0 => Some(0),
            None => None,
        };
        let mut index = first.unwrap_or(count.saturating_sub(1));
        for _ in 0..count {
            index %= count;
            if Some(index) == here {
                break;
            }
            self.load_entry(ctx, &presets[index].clone());
            if self.document.next_path() == Some(&presets[index].path) {
                return;
            }
            index = index.checked_add_signed(step).unwrap_or(count - 1);
        }
        if count == 0 && self.library.listed {
            self.notify(ctx, "There are no saved presets yet".to_owned());
        }
    }

    /// Loads preset `index` (zero-based) from the set list, or from all presets
    /// if the set list is empty. Used for MIDI Program Change.
    pub(super) fn load_preset_at(&mut self, ctx: &egui::Context, index: usize) {
        let mut presets = self.library.set_list(&self.store.settings.set_list);
        if presets.is_empty() {
            presets.clone_from(&self.library.listing.presets);
        }
        if let Some(entry) = presets.get(index).cloned() {
            self.load_entry(ctx, &entry);
        }
    }

    /// Shows a preset from the library. It is in memory already, so this does
    /// not wait for the disk.
    fn load_entry(&mut self, ctx: &egui::Context, entry: &Entry) {
        match &entry.contents {
            Ok((preset, text)) => {
                let loaded = Loaded {
                    path: entry.path.clone(),
                    text: text.clone(),
                    preset: preset.clone(),
                };
                self.leave(ctx, Leave::Load(Box::new(loaded)));
            }
            Err(error) => {
                let text = format!("Cannot open {}. {}", entry.name, sentence(error));
                self.notify(ctx, text);
            }
        }
    }

    /// Keeps edits in the library, in place of an older state of the same.
    /// Returns what they can be brought back by.
    pub(super) fn set_aside(&mut self, draft: Draft, replaces: Option<u64>) -> u64 {
        let id = self.library.new_draft();
        let draft = Arc::new(draft);
        self.library.drafts.push(Arc::new(Kept {
            id,
            draft: Ok(draft.clone()),
        }));
        if let Some(old) = replaces {
            self.library.drop_draft(old);
        }
        self.files
            .with_library(move |folder| match folder.keep(id, &draft, replaces) {
                Ok(()) => Done::Nothing,
                Err(error) => Done::NotKept(error),
            });
        id
    }

    /// Keeps edits like [`Self::set_aside`], but they stay on the board until
    /// [`Self::last_kept`] knows that they are on disk.
    pub(super) fn keep_last(&mut self, draft: Draft, replaces: Option<u64>) {
        let id = self.library.new_draft();
        self.files
            .with_library(move |folder| Done::LastKept(id, folder.keep(id, &draft, replaces)));
    }

    /// Goes on with edits that were set aside.
    pub(super) fn bring_back(&mut self, ctx: &egui::Context, id: u64) {
        let drafts = self.library.drafts();
        let Some(kept) = drafts.iter().find(|kept| kept.id == id) else {
            return;
        };
        match &kept.draft {
            Ok(draft) => {
                self.resume(ctx, id, draft);
                // It is on disk already, unless later edits to it have just taken
                // its place there. Were it written again right away, a chain that
                // crashes the application would do so at every start.
                let is_on_disk = !self.library.dropped.contains(&id);
                self.library.guarded = self.unsaved().filter(|_| is_on_disk);
            }
            Err(error) => {
                let text = format!("Cannot bring back the edits. {}", sentence(error));
                self.notify(ctx, text);
            }
        }
    }

    /// Drops edits that were set aside.
    pub(super) fn forget(&mut self, id: u64) {
        self.library.drop_draft(id);
        self.files.with_library(move |folder| {
            // At worst it is listed again next time.
            let _ = folder.forget(id);
            Done::Nothing
        });
    }

    /// Keeps a copy of the chain on disk while it has unsaved edits, so that a
    /// crash costs a second of work at most.
    pub(super) fn guard(&mut self, ctx: &egui::Context, now: f64) {
        // The project of a host has the chain in it.
        if self.files.library().is_none() || self.is_closing() || self.hosted {
            return;
        }
        let library = &mut self.library;
        if library.guarding || now < library.guard_at {
            if self.session.is_modified() || self.library.guarded.is_some() {
                let wait = (self.library.guard_at - now).max(0.02);
                ctx.request_repaint_after_secs(wait as f32);
            }
            return;
        }
        library.guard_at = now + GUARD_SECONDS;
        let draft = self.unsaved();
        if draft != self.library.guarded {
            self.library.guarded.clone_from(&draft);
            self.library.guarding = true;
            self.files
                .with_library(move |folder| Done::Guarded(folder.guard(draft.as_ref())));
        }
    }

    /// Removes the copy of the chain because the application ends as it should.
    pub(super) fn stop_guarding(&mut self) {
        self.files
            .with_library(|folder| Done::Guarded(folder.guard(None)));
    }

    pub(super) fn library_done(&mut self, ctx: &egui::Context, done: Done) {
        match done {
            Done::Listed(listing) => {
                self.library.listing = listing;
                self.library.listed = true;
            }
            Done::Models(models) => self.library.models = Some(models.into()),
            Done::ModelsAdded(attempts) => self.models_added(ctx, &attempts),
            Done::ModelRemoved(name, result) => self.model_removed(ctx, &name, result),
            Done::ModelPutBack(Ok(path)) => {
                let models = self.library.models.clone();
                let mut models = models.iter().flat_map(|models| models.iter());
                if let Some(model) = models.find(|model| model.path == path) {
                    self.show_in_drawer(model, false);
                }
            }
            Done::ModelPutBack(Err(error)) => {
                self.notify(ctx, format!("Not put back. {}", sentence(&error)));
            }
            Done::Recovered(id) => {
                let untouched = self.document.path().is_none() && self.session.chain().is_empty();
                if untouched && !self.library.opened {
                    self.bring_back(ctx, id);
                    let text = "Tonebench stopped unexpectedly. Your unsaved edits are back.";
                    self.notify(ctx, text.to_owned());
                } else {
                    let text = "Edits from before Tonebench stopped unexpectedly were kept";
                    self.notify_with(ctx, text.to_owned(), NoticeAction::BringBack(id));
                }
            }
            Done::Duplicated(Ok(added)) => self.show_in_panel(added.path),
            Done::Duplicated(Err(error)) => {
                self.notify(ctx, format!("Not duplicated. {}", sentence(&error)));
            }
            Done::ImportFrom(path) => self.import(ctx, path),
            Done::Imported(Ok(added)) => {
                self.notify(ctx, format!("Imported {}", added.preset.name));
                // It may have brought amps and cabinets.
                self.files.with_models(|_| Done::Nothing);
                if matches!(self.popup, Some(Popup::Library(_))) {
                    self.popup = None;
                }
                let loaded = Loaded {
                    path: added.path,
                    text: added.text,
                    preset: added.preset,
                };
                self.leave(ctx, Leave::Load(Box::new(loaded)));
            }
            Done::Imported(Err(error)) => {
                self.notify(ctx, format!("Not imported. {}", sentence(&error)));
            }
            Done::ExportTo(path) => {
                let from = self.library.exporting.take();
                if let Some(preset) = from.and_then(|from| self.preset_to_export(&from)) {
                    self.export(ctx, path, preset, false);
                }
            }
            Done::Exported(path, preset, Err(SaveError::WouldOverwrite)) => {
                self.popup = Some(Popup::Overwrite(Replacing::Export(path, preset)));
            }
            Done::Exported(_, preset, Err(error)) => {
                let text = format!("{} was not exported. {}", preset.name, sentence(&error));
                self.notify(ctx, text);
            }
            Done::Exported(_, preset, Ok(missing)) => {
                let text = if missing.is_empty() {
                    format!("Exported {}", preset.name)
                } else {
                    let missing = missing.join(", ");
                    format!("Exported {}, but {missing} could not be found", preset.name)
                };
                self.notify(ctx, text);
            }
            Done::Deleted(name, Ok(path)) => {
                self.notify_with(ctx, format!("Deleted {name}"), NoticeAction::PutBack(path));
            }
            Done::Deleted(name, Err(error)) => {
                let text = format!("{name} was not deleted. {}", sentence(&error));
                self.notify(ctx, text);
            }
            Done::PutBack(Ok(path)) => self.show_in_panel(path),
            Done::PutBack(Err(error)) => {
                self.notify(ctx, format!("Not put back. {}", sentence(&error)));
            }
            Done::NotKept(error) => {
                let text = "Your edits can only be kept until Tonebench is closed";
                self.notify(ctx, format!("{text}. {}", sentence(&error)));
            }
            Done::LastKept(id, result) => self.last_kept(ctx, id, result),
            Done::NoStarter(error) => {
                let text = "The included presets could not be added";
                self.notify(ctx, format!("{text}. {}", sentence(&error)));
            }
            Done::Guarded(result) => {
                self.library.guarding = false;
                if let Err(error) = result
                    && !std::mem::replace(&mut self.library.unguarded, true)
                {
                    let text = "Unsaved edits would not survive a crash";
                    self.notify(ctx, format!("{text}. {}", sentence(&error)));
                }
            }
            // These are not about the library, see `Shell::poll_files`. They are
            // listed so that nothing new can be forgotten.
            Done::Nothing
            | Done::Cancelled
            | Done::Crashed
            | Done::SaveTo(_)
            | Done::OpenFrom(_)
            | Done::Chosen(..)
            | Done::Read(..)
            | Done::Wrote(..)
            | Done::Renamed { .. }
            | Done::Recognised(..) => {}
        }
    }

    /// Stops waiting for answers that will never come.
    pub(super) fn abandon_library_work(&mut self) {
        self.library.guarding = false;
        self.library.adding = 0;
    }

    /// Copies a preset from elsewhere into the library.
    pub(super) fn import(&mut self, ctx: &egui::Context, path: PathBuf) {
        let Some(root) = self.files.library().map(Path::to_owned) else {
            self.notify(ctx, "There is no folder to import it to".to_owned());
            return;
        };
        let names = self.library.preset_names();
        self.files.alongside(ctx, move || {
            Done::Imported(bundle::import(&path, &root, &names))
        });
    }

    /// Carries out the button of a message.
    pub(super) fn follow(&mut self, ctx: &egui::Context, action: NoticeAction) {
        match action {
            NoticeAction::BringBack(id) => self.bring_back(ctx, id),
            NoticeAction::PutBack(path) => {
                self.files
                    .with_library(move |folder| Done::PutBack(folder.put_back(&path)));
            }
            NoticeAction::PutBackModel(path) => {
                self.files
                    .with_models(move |shelf| Done::ModelPutBack(shelf.put_back(&path)));
            }
            NoticeAction::Keep(draft) => {
                self.set_aside(Arc::unwrap_or_clone(draft), None);
            }
            NoticeAction::FollowTempo => self.follow_with_delays(),
        }
        ctx.request_repaint();
    }

    /// Takes the message about something that was just removed.
    fn take_undo(&mut self) -> Option<NoticeAction> {
        let is_removal = |notice: &mut super::Notice| {
            let action = notice.action.as_ref();
            action.is_some_and(|action| {
                !matches!(
                    action,
                    NoticeAction::BringBack(_) | NoticeAction::FollowTempo
                )
            })
        };
        self.notice.take_if(is_removal)?.action
    }

    fn start_import(&mut self, ctx: &egui::Context) {
        if self.dialog_free(ctx) {
            self.dialog = Some(Dialog::Import);
        }
    }

    fn start_export(&mut self, ctx: &egui::Context, entry: &Entry) {
        if self.dialog_free(ctx) {
            self.library.exporting = Some(entry.path.clone());
            let name = folder::safe_name(&entry.name);
            self.dialog = Some(Dialog::Export { name });
        }
    }

    /// What one hears is what one shares, so edits to the current preset count.
    fn preset_to_export(&self, path: &Path) -> Option<tonebench_engine::Preset> {
        if self.document.path() == Some(path) {
            return Some(self.session.preset(&self.document.name));
        }
        let contents = &self.library.entry(path)?.contents;
        contents.as_ref().ok().map(|(preset, _)| preset.clone())
    }

    fn rename_entry(&mut self, path: PathBuf, name: String) {
        if self.document.path() == Some(&path) {
            self.document.start_renaming();
        }
        self.files.with_library(move |folder| Done::Renamed {
            result: folder.rename(&path, &name),
            from: path,
            name,
        });
    }

    /// Keeps the set list and the panel up with a new file name.
    pub(super) fn library_renamed(&mut self, from: &Path, to: &Path) {
        let [from, to_name] = [from, to].map(|path| {
            let name = path.file_name().unwrap_or_default();
            name.to_string_lossy().into_owned()
        });
        if let Some(place) = (self.store.settings.set_list.iter_mut()).find(|name| **name == from) {
            *place = to_name;
            self.store.save();
        }
        self.show_in_panel(to.to_owned());
    }

    fn duplicate_entry(&mut self, path: PathBuf) {
        self.files
            .with_library(move |folder| Done::Duplicated(folder.duplicate(&path)));
    }

    /// Deletes a preset. If it is the current one, its chain stays on the board
    /// and saving brings the file back.
    fn delete_entry(&mut self, entry: &Entry) {
        let (path, name) = (entry.path.clone(), entry.name.clone());
        self.files
            .with_library(move |folder| Done::Deleted(name, folder.delete(&path)));
    }
}

impl Library {
    /// A number for edits that are about to be kept.
    fn new_draft(&mut self) -> u64 {
        self.last_draft = folder::now().max(self.last_draft + 1);
        self.last_draft
    }

    fn drop_draft(&mut self, id: u64) {
        self.drafts.retain(|kept| kept.id != id);
        self.dropped.insert(id);
    }
}
