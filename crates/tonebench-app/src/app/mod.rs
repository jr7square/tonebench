//! The desktop application: a window with the board in it, and the chrome
//! around it.
//!
//! [`Shell`] is the whole interface without a window, so that it can be drawn
//! and tested offscreen. The player's edits go to a [`session::Session`], which
//! owns history and the engine; [`stage::Stage`] shows the result.

pub mod audio;
mod audio_panel;
mod chrome;
mod dashboard;
mod document;
mod drawer;
pub mod effects;
pub mod files;
pub mod hosted;
pub mod keys;
pub mod lanes;
pub mod latency;
pub mod library;
pub mod meters;
pub mod midi;
mod midi_panel;
pub mod note_panel;
pub mod notes;
pub mod offscreen;
mod overlay;
mod pictures;
pub mod pointer;
pub mod session;
pub mod settings;
pub mod silent;
mod snapshots;
pub mod stage;
mod stereo;
pub mod style;
mod tape;
pub mod tempo;
mod tempo_tag;
#[cfg(test)]
mod tests;
mod tuner;
pub mod value;
pub mod view;
mod zoom;

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use eframe::{
    egui::{self, Id, Pos2, Rect, Ui, ViewportCommand},
    egui_wgpu,
};
use tonebench_dsp::Kind;
use tonebench_engine::{
    BlockId, CcMode, Error, Lane, MidiBinding, MidiMessage, Place, SPLIT, Side,
};

use self::{
    audio::Audio,
    dashboard::Dashboard,
    document::{Document, Popup},
    drawer::{Drawer, Goal},
    effects::engine,
    files::{Dialog, Files},
    keys::Command,
    lanes::Routed as _,
    library::{Library, NoticeAction, models::Gear},
    meters::Meters,
    midi::{LearnTarget, Midi, MidiAction, Report as MidiReport},
    overlay::Editing,
    pointer::{BoardEvent, Pointer},
    session::Session,
    settings::Store,
    silent::Silent,
    snapshots::RenamingSnapshot,
    stage::Stage,
    tempo::Tempo,
    tuner::Tuner,
};
use crate::gear::Stomp;
use crate::motion::{Input, Intent};

/// Longest animation step, so that a hiccup does not make things jump.
const LONGEST_STEP: f64 = 0.1;
/// First step after a pause, about one frame.
const FIRST_STEP: f64 = 1.0 / 60.0;
/// Wait before trying a busy engine again.
const RETRY_SECONDS: f32 = 0.005;
/// Time between looks at files that are being loaded.
const LOADING_SECONDS: f32 = 0.03;
/// Wait before freeing removed effects, by when they have faded out.
const COLLECT_SECONDS: f64 = 0.2;
/// How long a message stays.
const NOTICE_SECONDS: f64 = 6.0;

/// The interface.
pub struct Shell {
    session: Session,
    store: Store,
    audio: Audio,
    midi: Midi,
    /// DAW MIDI messages queued by [`hosted::Interface`] for the current frame.
    pending_midi: Vec<MidiMessage>,
    meters: Meters,
    /// Runs the engine while there is no live audio.
    silent: Option<Silent>,
    stage: Stage,
    pointer: Pointer,
    dashboard: Dashboard,
    /// The part of the window where the board can be seen.
    board_area: Rect,
    /// Where the tapes of the last frame are, which are not part of the board.
    tapes: Vec<Rect>,
    files: Files,
    library: Library,
    document: Document,
    drawer: Option<Drawer>,
    /// The kind of gear that the drawer shows beside its list.
    open_section: Option<Kind>,
    popup: Option<Popup>,
    tempo: Tempo,
    /// Inline rename state for a snapshot slot, if open.
    renaming_snapshot: Option<RenamingSnapshot>,
    /// Takes the place of the board while it is open.
    tuner: Option<Tuner>,
    selected: Option<BlockId>,
    /// Whether the player is getting around by keyboard, which needs clearer
    /// marks than the pointer does.
    by_keyboard: bool,
    editing: Option<Editing>,
    /// Where the readout was in the last frame, if it can be clicked.
    readout: Option<Rect>,
    notice: Option<Notice>,
    /// A native dialog that is waiting to be shown by the window.
    dialog: Option<Dialog>,
    /// Block to scroll to once it has a position.
    reveal: Option<BlockId>,
    /// Time of the last frame, if something was moving then.
    last_frame: Option<f64>,
    /// When to collect effects the engine has retired.
    collect_at: Option<f64>,
    title: String,
    /// Whether to start again after closing.
    restarting: bool,
    /// Whether this is a plugin, in another program that has the audio devices and
    /// keeps the chain in its own project.
    hosted: bool,
    /// Whether that program decides about the tempo.
    tempo_is_given: bool,
}

struct Notice {
    text: String,
    until: f64,
    action: Option<NoticeAction>,
}

/// What has the keyboard: a block, or one of its controls.
type Focus = (BlockId, Option<usize>);

fn block_widget(id: BlockId) -> Id {
    Id::unique(("block", id))
}

fn knob_widget(id: BlockId, param: usize) -> Id {
    Id::unique(("knob", id, param))
}

/// Gives a widget the keyboard. The key press that asked for it may be an arrow
/// key, with which egui would move on to yet another widget.
fn focus_on(ctx: &egui::Context, widget: Id) {
    ctx.memory_mut(|memory| {
        memory.request_focus(widget);
        memory.move_focus(egui::FocusDirection::None);
    });
}

impl Shell {
    /// Creates an empty board and prepares `ctx` for it.
    #[must_use]
    pub fn new(ctx: &egui::Context, store: Store) -> Self {
        style::install(ctx);
        let (controller, processor) = engine(silent::SAMPLE_RATE, silent::BLOCK);
        let mut stage = Stage::default();
        stage.set_reduced_motion(store.settings.reduced_motion);
        Self {
            session: Session::new(controller),
            audio: Audio::default(),
            midi: Midi::default(),
            pending_midi: Vec::new(),
            meters: Meters::default(),
            silent: Some(Silent::start(processor)),
            files: Files::start(ctx, store.folder.clone()),
            library: Library::default(),
            store,
            stage,
            pointer: Pointer::default(),
            dashboard: Dashboard::default(),
            board_area: Rect::ZERO,
            tapes: Vec::new(),
            document: Document::default(),
            drawer: Some(Drawer::default()),
            open_section: None,
            popup: None,
            tempo: Tempo::default(),
            renaming_snapshot: None,
            tuner: None,
            selected: None,
            by_keyboard: false,
            editing: None,
            readout: None,
            notice: None,
            dialog: None,
            reveal: None,
            last_frame: None,
            collect_at: None,
            title: String::new(),
            restarting: false,
            hosted: false,
            tempo_is_given: false,
        }
    }

    /// Opens a preset file in the background.
    pub fn open(&mut self, ctx: &egui::Context, path: PathBuf) {
        self.drawer = None;
        self.library.opened = true;
        if files::has_extension(&path, library::bundle::EXTENSION) {
            self.import(ctx, path);
        } else {
            self.files.read(path);
        }
    }

    /// Takes a request to show a native file dialog.
    pub fn take_dialog(&mut self) -> Option<Dialog> {
        self.dialog.take()
    }

    /// Queues DAW MIDI messages to be processed during the next [`Shell::ui`] frame.
    pub(super) fn queue_midi(&mut self, messages: Vec<MidiMessage>) {
        self.pending_midi.extend(messages);
    }

    /// Feeds one MIDI message directly into the interface (used by standalone, DAW, and tests).
    pub fn handle_midi_message(&mut self, ctx: &egui::Context, message: MidiMessage, now: f64) {
        self.midi.last_message = Some((message, now));
        if let Some(target) = self.midi.learning {
            if let Some(binding) = MidiBinding::learn(message, CcMode::Toggle) {
                let name = self.learn_target_name(target);
                match target {
                    LearnTarget::BlockBypass(id) => {
                        self.session.commit();
                        self.session.set_midi_bypass(id, Some(binding));
                        self.session.commit();
                    }
                    other => self.set_global_midi_binding(other, Some(binding)),
                }
                self.midi.learning = None;
                self.notify(ctx, format!("Mapped {binding} to {name}"));
                ctx.request_repaint();
            }
            return;
        }
        let actions = midi::route(message, &self.store.settings.midi, self.session.chain());
        for action in actions {
            match action {
                MidiAction::SetBypassed(id, bypassed) => {
                    self.session.set_bypassed_live(id, bypassed);
                }
                MidiAction::TapTempo => self.tap(ctx, None),
                MidiAction::RecallSnapshot(slot) => {
                    self.finish_tapping();
                    self.session.recall_scene(slot, self.tempo_is_given);
                }
                MidiAction::StepSnapshot(step) => {
                    self.finish_tapping();
                    self.session.step_scene(step, self.tempo_is_given);
                }
                MidiAction::StepPreset(step) => self.step_preset(ctx, step),
                MidiAction::LoadPreset(index) => self.load_preset_at(ctx, index),
            }
        }
        ctx.request_repaint();
    }

    fn poll_midi(&mut self, ctx: &egui::Context, now: f64) {
        while let Some(report) = self.midi.poll() {
            match report {
                MidiReport::Ports(ports) => self.midi.ports = Some(ports),
                MidiReport::State(state) => self.midi.state = state,
                MidiReport::Message(message) => self.handle_midi_message(ctx, message, now),
            }
        }
        let queued = std::mem::take(&mut self.pending_midi);
        for message in queued {
            self.handle_midi_message(ctx, message, now);
        }
    }

    /// Draws one frame and handles its input.
    pub fn ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if let Some(problem) = self.store.problem.take() {
            let text = format!("Settings cannot be read and will not be saved. {problem}");
            self.notify(&ctx, text);
        }
        self.poll_files(&ctx);
        self.poll_audio(&ctx);
        self.poll_midi(&ctx, now);
        self.guard_closing(&ctx);
        self.take_dropped_files(&ctx);
        self.watch_levels(&ctx, now);
        self.poll_tapping(&ctx, now);
        self.listen(&ctx, now);

        // The board goes behind the chrome, but is drawn once this frame's
        // input has been handled.
        let area = ui.max_rect();
        let board_shape = ui.painter().add(egui::Shape::Noop);
        self.top_bar(ui);
        let clear = self.make_room(ui, area);
        let board = self.board_area;

        self.handle_keys(&ctx);
        self.handle_pointer(ui, board, now);
        self.handle_carry(&ctx, board);
        self.apply_intents(&ctx);
        self.recognise_captures(&ctx);
        self.stage.show(self.session.chain(), self.session.tempo());
        self.update_dashboard(&ctx);
        self.apply_gains();
        self.sync_engine(&ctx, now);
        self.guard(&ctx, now);

        let elapsed = match self.last_frame {
            Some(last) => (now - last).min(LONGEST_STEP),
            None => FIRST_STEP,
        };
        let on_board =
            self.pointer.on_board() || self.stage.carried().is_some_and(|(_, over)| over);
        let pointer = self.pointer.position().filter(|_| on_board);
        let mut moving = self.stage.step(elapsed as f32, pointer);
        moving |= (self.dashboard).step(elapsed as f32, self.stage.reduced_motion());
        self.last_frame = moving.then_some(now);
        if moving {
            ctx.request_repaint();
        }

        let highlight = self.focused_knob(&ctx).filter(|_| self.by_keyboard);
        self.stage.set_focus(highlight);
        self.dashboard.set_focus(highlight);
        self.stage.compose();
        if let Some(id) = self.reveal.take() {
            let controls = self.focused_knob(&ctx).is_some();
            self.stage.reveal(id, controls);
            ctx.request_repaint();
        }
        if self.tuner.is_some() {
            self.show_tuner(ui, board_shape, area, clear);
        } else {
            ui.painter()
                .set(board_shape, self.stage.paint(ui.ctx(), area));
            self.show_dashboard(ui);
            self.gear_widgets(ui, clear);
            self.overlays(ui, board);
        }
        self.popups(&ctx);
        self.show_notice(&ctx, board, now);
        self.set_cursor(&ctx);
        self.update_title(&ctx);
        self.watch_settings(&ctx);
    }

    /// Tells the player if settings cannot be written.
    fn watch_settings(&mut self, ctx: &egui::Context) {
        if let Some(problem) = self.store.take_failure() {
            let text = format!("Settings are not being saved. {}", sentence(&problem));
            self.notify(ctx, text);
        }
        if self.store.is_saving() {
            ctx.request_repaint_after_secs(LOADING_SECONDS);
        }
    }

    /// Shows the drawer and shares the rest of the window between the board and
    /// the dashboard. Returns that rest.
    fn make_room(&mut self, ui: &mut Ui, area: Rect) -> Rect {
        let free = ui.available_rect_before_wrap();
        let height = Dashboard::height(area.height());
        let place = free.with_min_y(free.bottom() - height);
        self.dashboard.set_place(place);
        let clear = if self.tuner.is_none() {
            // The drawer ends where the dashboard is now.
            let above = free.with_max_y(free.bottom() - self.dashboard.visible_height());
            let mut above = ui.new_child(egui::UiBuilder::new().max_rect(above));
            self.drawer(&mut above);
            let clear = above.available_rect_before_wrap();
            clear.with_max_y(free.bottom())
        } else {
            free
        };
        // The board makes room for all of it at once, and gets there smoothly.
        let is_open = self.dashboard.block().is_some();
        let dock = if is_open { height } else { 0.0 };
        let tools = if is_open { overlay::STRIP } else { 0.0 };
        self.board_area = clear.with_max_y(clear.bottom() - dock);
        let scale = ui.ctx().pixels_per_point();
        self.stage.set_area(area, clear, dock + tools, scale);
        clear
    }

    /// Opens the dashboard for the selected gear while its own knobs are too small.
    fn update_dashboard(&mut self, ctx: &egui::Context) {
        let before = self.dashboard.block();
        // Nothing moves away from under a hand that holds something.
        let wanted = if self.is_holding() || self.stage.carried().is_some() {
            before
        } else {
            let is_wanted = self.stage.is_far() && self.tuner.is_none();
            self.selected.filter(|_| is_wanted)
        };
        let block = wanted.and_then(|id| self.session.block(id));
        let block = block.map(|block| (block, self.stage.boxes(block.id)));
        self.dashboard.show(block, self.session.tempo());
        let now = self.dashboard.block();
        if now != before {
            self.reveal = self.reveal.or(now);
            ctx.request_repaint();
        }
    }

    /// Whether the player is using something on the board or the dashboard.
    fn is_holding(&self) -> bool {
        self.pointer.held() || self.dashboard.held()
    }

    /// Where the player can use a control: in the dashboard if it is there.
    fn knob_rect(&self, id: BlockId, param: usize) -> Option<Rect> {
        if self.dashboard.block() == Some(id) {
            self.dashboard.knob_rect(param)
        } else {
            self.stage.knob_rect(id, param)
        }
    }

    fn sync_engine(&mut self, ctx: &egui::Context, now: f64) {
        match self.session.sync_engine() {
            Ok(progress) => {
                if (progress.sent || progress.busy)
                    && let Some(silent) = &self.silent
                {
                    silent.wake();
                }
                if progress.busy {
                    ctx.request_repaint_after_secs(RETRY_SECONDS);
                }
                if progress.retired {
                    self.collect_at = Some(now + COLLECT_SECONDS);
                }
            }
            Err(error) => self.notify(ctx, format!("The engine refused a change: {error}")),
        }
        if self.session.collect() {
            // Loaded files are handed over by looking again.
            if let Some(silent) = &self.silent {
                silent.wake();
            }
            ctx.request_repaint_after_secs(LOADING_SECONDS);
        }
        // Removed effects can be large, so do not keep them until the next edit.
        match self.collect_at {
            Some(at) if now >= at => self.collect_at = None,
            Some(at) => ctx.request_repaint_after_secs((at - now) as f32),
            None => {}
        }
    }

    fn handle_pointer(&mut self, ui: &Ui, clear: Rect, now: f64) {
        let ctx = ui.ctx();
        let blocked =
            self.popup.is_some() || self.tuner.is_some() || self.stage.carried().is_some();
        let layer = ui.layer_id();
        let is_board = |position: Pos2| {
            !blocked
                && !self.dashboard.held()
                && clear.contains(position)
                && !self.dashboard.covers(position)
                && !self.tapes.iter().any(|tape| tape.contains(position))
                && ctx.layer_id_at(position).is_none_or(|top| top == layer)
        };
        let (events, fine) = ctx.input(|i| (i.events.clone(), i.modifiers.shift));
        let mut out = Vec::new();
        let view = &self.stage.view;
        let to_board = |position| view.to_board(position);
        self.pointer
            .translate(&events, now, fine, is_board, to_board, &mut out);
        for event in out {
            self.stage.input(event);
            if matches!(event, BoardEvent::Zoom { .. }) {
                // Whether knobs are large enough is looked at in the next frame.
                ctx.request_repaint();
            }
            let pressed = matches!(
                event,
                BoardEvent::Input(Input::Pressed(_) | Input::DoubleClicked(_))
            );
            if pressed {
                self.begin_gesture();
                let widget = match (self.stage.hovered_knob(), self.stage.hover()) {
                    (Some((id, param)), _) => Some(knob_widget(id, param)),
                    (None, Some(hover)) => Some(block_widget(hover.id)),
                    (None, None) => None,
                };
                ctx.memory_mut(|memory| match (widget, memory.focused()) {
                    (Some(widget), _) => memory.request_focus(widget),
                    (None, Some(focused)) => memory.surrender_focus(focused),
                    (None, None) => {}
                });
                // Bare board may be about to be moved along, which is no reason to
                // let go of what is selected. A mere click is.
                self.selected = self
                    .stage
                    .hover()
                    .map_or(self.selected, |hover| Some(hover.id));
            }
        }
        if let Some(at) = self.pointer.position() {
            self.stage.pull_to(at);
        }

        let is_free = |position: Pos2| {
            !blocked
                && !self.pointer.held()
                && ctx.layer_id_at(position).is_none_or(|top| top == layer)
        };
        let pressed = self.dashboard.input(&events, now, fine, is_free);
        if let (Some(knob), Some(id)) = (pressed, self.dashboard.block()) {
            self.begin_gesture();
            let widget = knob.map_or(block_widget(id), |param| knob_widget(id, param));
            ctx.memory_mut(|memory| memory.request_focus(widget));
        }
    }

    /// Finishes whatever was going on, because the pointer takes hold of something.
    fn begin_gesture(&mut self) {
        self.by_keyboard = false;
        self.finish_tapping();
        self.session.commit();
        self.editing = None;
    }

    fn apply_intents(&mut self, ctx: &egui::Context) {
        let intents = self.stage.intents();
        for intent in intents.into_iter().chain(self.dashboard.intents()) {
            match intent {
                Intent::Insert { to } => {
                    if let Some((id, gear)) = self.stage.take_dropped() {
                        self.add(ctx, id, &gear, to);
                    }
                }
                Intent::Move { id, to } => {
                    let moved = self.session.move_to(id, to);
                    self.explain(ctx, moved);
                }
                Intent::SetKnob { id, param, travel } => {
                    self.session.set_travel(id, param, travel);
                }
                Intent::SetBypassed { id, bypassed } => self.session.set_bypassed(id, bypassed),
                Intent::Select(id) => self.selected = id,
                Intent::GestureEnded => {
                    self.session.commit();
                    self.stage.straighten();
                    self.dashboard.straighten();
                }
            }
        }
    }

    /// Follows gear being dragged out of the drawer.
    fn handle_carry(&mut self, ctx: &egui::Context, clear: Rect) {
        if self.stage.carried().is_none() {
            return;
        }
        let (position, held) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        if let Some(position) = position {
            self.stage.carry_to(position, clear.contains(position));
        }
        if !held {
            self.stage.put_down();
        }
    }

    /// Adds gear to the board.
    fn add(&mut self, ctx: &egui::Context, id: BlockId, gear: &Gear, to: Place) {
        self.session.commit();
        let inserted = self.session.insert(id, gear.effect, to);
        if self.explain(ctx, inserted).is_none() {
            return;
        }
        self.use_file_of(id, gear);
        self.session.commit();
        self.select(ctx, id);
    }

    /// Selects a block and scrolls to it.
    fn select(&mut self, ctx: &egui::Context, id: BlockId) {
        self.selected = Some(id);
        self.reveal = Some(id);
        ctx.request_repaint();
    }

    /// Adds gear after the selected block, or at the end. A selected split is
    /// filled first if one of its lanes is empty.
    fn add_after_selection(&mut self, ctx: &egui::Context, gear: impl Into<Gear>) {
        let chain = self.session.chain();
        let selected = self.selected.and_then(|id| self.session.block(id));
        let empty_lane = selected.filter(|block| block.is_split()).and_then(|split| {
            let lanes = [Side::A, Side::B].map(|side| Lane::Branch(split.id, side));
            (lanes.into_iter()).find(|lane| lanes::children(chain, *lane).next().is_none())
        });
        let to = match (empty_lane, selected) {
            (Some(lane), _) => Place { lane, index: 0 },
            (None, Some(block)) => {
                let place = lanes::place(chain, block.id).unwrap_or_default();
                Place {
                    index: place.index + 1,
                    ..place
                }
            }
            (None, None) => Place::from(usize::MAX),
        };
        let id = self.session.new_id();
        self.add(ctx, id, &gear.into(), to);
    }

    /// Adds gear that plays alongside a block, in one undo step. With
    /// `spread`, one is heard on the left and the other on the right.
    fn add_in_parallel(&mut self, ctx: &egui::Context, with: BlockId, gear: &Gear, spread: bool) {
        self.session.commit();
        let added = self.session.insert_beside(with, gear.effect, spread);
        let Some(id) = self.explain(ctx, added) else {
            return;
        };
        self.use_file_of(id, gear);
        self.session.commit();
        self.select(ctx, id);
    }

    fn pick_up(&mut self, ctx: &egui::Context, gear: Gear) {
        if self.session.has_room() {
            let id = self.session.new_id();
            self.stage.pick_up(id, gear);
        } else {
            self.notify(ctx, sentence(&Error::ChainFull));
        }
    }

    fn focus(&self, ctx: &egui::Context) -> Option<Focus> {
        let focused = ctx.memory(|memory| memory.focused())?;
        self.session.chain().iter().find_map(|block| {
            if focused == block_widget(block.id) {
                return Some((block.id, None));
            }
            (0..block.effect.params.len())
                .find(|param| focused == knob_widget(block.id, *param))
                .map(|param| (block.id, Some(param)))
        })
    }

    fn focused_knob(&self, ctx: &egui::Context) -> Option<(BlockId, usize)> {
        self.focus(ctx).and_then(|(id, param)| Some((id, param?)))
    }

    fn handle_keys(&mut self, ctx: &egui::Context) {
        let focused = ctx.memory(|memory| memory.focused());
        let focus = self.focus(ctx);
        let typing = ctx.text_edit_focused();
        let elsewhere = focused.is_some() && focus.is_none();
        if self.stage.carried().is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.stage.cancel_carry();
            }
            return;
        }
        if self.popup.is_some() {
            return;
        }
        if self.midi.learning.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.midi.learning = None;
            ctx.request_repaint();
            return;
        }
        if self.tempo.chooser.is_some() && ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.close_chooser(ctx);
            return;
        }
        if self.tuner.is_some() {
            self.tuner_keys(ctx);
            return;
        }
        if !typing && let Some((id, Some(param))) = focus {
            self.start_typing(ctx, id, param);
        }
        let presses = ctx.input(|i| {
            let presses = i.events.iter().filter_map(|event| match event {
                egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } => {
                    let command = keys::command(*key, *modifiers)?;
                    (!repeat || command.repeats()).then_some(command)
                }
                _ => None,
            });
            presses.collect::<Vec<_>>()
        });
        for command in presses {
            // Escape belongs to a gesture while there is one.
            let wanted = !(typing && !command.is_global()
                || self.editing.is_some() && !command.is_global()
                || elsewhere && command.yields_to_focus()
                || self.is_holding());
            if wanted {
                self.run(ctx, command);
            }
        }
        let turning =
            ctx.input(|i| i.key_down(egui::Key::ArrowUp) || i.key_down(egui::Key::ArrowDown));
        let idle = !turning && !self.is_holding() && !self.tempo.is_tapping();
        if idle && self.by_keyboard {
            // Holding an arrow key is one gesture.
            self.session.commit();
        }
        // A command may have moved it.
        let focus = self.focus(ctx);
        if focus.is_some_and(|(id, _)| self.selected != Some(id)) {
            // Moved here with Tab or by a screen reader.
            self.selected = focus.map(|(id, _)| id);
            self.reveal = self.selected;
            self.by_keyboard = true;
        } else if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
            self.by_keyboard = true;
            self.reveal = focus.map(|(id, _)| id);
        }
    }

    /// Carries out a command from the keyboard or a button.
    fn run(&mut self, ctx: &egui::Context, command: Command) {
        if command != Command::Tap {
            self.finish_tapping();
        }
        if !command.continues() {
            self.session.commit();
        }
        let block = self.selected.filter(|id| self.session.index(*id).is_some());
        let knob = self.focused_knob(ctx);
        match command {
            Command::New => self.leave(ctx, document::Leave::New),
            Command::Presets => self.toggle_library(ctx),
            Command::StepPreset(step) => self.step_preset(ctx, step),
            Command::Save => self.save(ctx),
            Command::SaveAs => self.save_as(ctx),
            Command::Undo => self.session.undo(),
            Command::Redo => self.session.redo(),
            Command::Gear => self.toggle_drawer(Goal::Add),
            Command::Swap => match block {
                Some(id) if self.is_split(id) => self.session.swap_lanes(id),
                Some(id) => self.toggle_drawer(Goal::Swap(id)),
                None => {}
            },
            Command::Parallel => {
                // Said now, not after choosing something.
                let possible = block.map(|id| self.session.check_parallel(id));
                if let (Some(id), Some(possible)) = (block, possible)
                    && self.explain(ctx, possible).is_some()
                {
                    self.toggle_drawer(Goal::Parallel {
                        with: id,
                        spread: self.suits_spread(id),
                    });
                }
            }
            Command::Split => {
                let place = block.and_then(|id| lanes::place(self.session.chain(), id));
                let to = place.map_or(Place::from(usize::MAX), |place| Place {
                    index: place.index + 1,
                    ..place
                });
                let id = self.session.new_id();
                self.add(ctx, id, &Gear::from(&SPLIT), to);
            }
            Command::Spread => {
                if let Some(id) = block.filter(|id| self.is_split(*id)) {
                    self.session.set_spread(id, !self.session.is_spread(id));
                }
            }
            Command::Duplicate => {
                if let Some(id) = block {
                    let copy = self.session.duplicate(id);
                    if let Some(copy) = self.explain(ctx, copy) {
                        self.select(ctx, copy);
                    }
                }
            }
            Command::Tap if self.tempo_is_given => {}
            Command::Tap => self.tap(ctx, None),
            Command::Snapshot(slot) => {
                self.session.select_scene(slot, self.tempo_is_given);
            }
            Command::StepSnapshot(step) => {
                self.session.step_scene(step, self.tempo_is_given);
            }
            Command::Follow => {
                if let Some((id, param)) = knob {
                    self.toggle_follow(id, param);
                }
            }
            Command::Zoom(steps) => self.zoom(steps),
            Command::Fit => self.stage.view.show_all(),
            Command::Audio if self.hosted => {}
            Command::Audio => self.open_audio_panel(ctx),
            Command::Midi => self.open_midi_panel(ctx),
            Command::Tuner => self.toggle_tuner(ctx),
            Command::Help => self.popup = Some(Popup::Help),
            Command::Previous | Command::Next | Command::Across(_) => {
                self.select_neighbour(ctx, command);
            }
            Command::Turn(_) | Command::TurnTo(_) | Command::Reset | Command::Type => {
                self.by_keyboard = true;
                match (knob, block) {
                    (Some((id, param)), _) => self.adjust(id, param, command),
                    (None, Some(id)) => {
                        focus_on(ctx, knob_widget(id, 0));
                    }
                    (None, None) => {}
                }
            }
            Command::Shift(_) | Command::ShiftAcross(_) => {
                let chain = self.session.chain();
                let to = block.and_then(|id| match command {
                    Command::ShiftAcross(side) => lanes::step_across(chain, id, side),
                    Command::Shift(places) => lanes::step(chain, id, places > 0),
                    _ => None,
                });
                if let Some((id, to)) = block.zip(to) {
                    let moved = self.session.move_to(id, to);
                    self.explain(ctx, moved);
                    self.reveal = Some(id);
                }
            }
            Command::File => {
                if let Some(id) = block {
                    self.choose_model(id);
                }
            }
            Command::Bypass => {
                if let Some(block) = block.and_then(|id| self.session.block(id)) {
                    let (id, bypassed) = (block.id, !block.bypassed);
                    self.session.set_bypassed(id, bypassed);
                }
            }
            Command::Stereo => {
                let block = block.and_then(|id| self.session.block(id));
                if let Some(block) = block.filter(|block| !block.is_split()) {
                    let (id, stereo) = (block.id, !block.stereo);
                    self.session.set_stereo(id, stereo);
                }
            }
            Command::Remove => {
                if let Some(id) = block {
                    self.remove(ctx, id);
                }
            }
            Command::Deselect => self.let_go(ctx),
        }
        if !command.continues() {
            self.session.commit();
        }
        if self
            .selected
            .is_some_and(|id| self.session.index(id).is_none())
        {
            self.selected = None;
        }
        ctx.request_repaint();
    }

    fn is_split(&self, id: BlockId) -> bool {
        self.session.block(id).is_some_and(|block| block.is_split())
    }

    /// Whether to suggest panning a block and what is added alongside it. That
    /// suits two amps, unless one of them is already part of a panned pair:
    /// panning it again could silence it.
    fn suits_spread(&self, id: BlockId) -> bool {
        let chain = self.session.chain();
        let Some(index) = self.session.index(id) else {
            return false;
        };
        let inside = &chain[lanes::span(chain, index)];
        let outer = |id: &BlockId| match self.session.block(*id)?.lane {
            Lane::Main => None,
            Lane::Branch(split, _) => Some(split),
        };
        let mut around = std::iter::successors(outer(&id), outer);
        let is_amp = |block: &session::Block| {
            let model = self.model_of(block.id);
            block.effect.id == "nam" && model.is_none_or(|model| Stomp::of(model.kind).is_none())
        };
        inside.iter().any(is_amp)
            && !inside.iter().any(|block| self.session.is_spread(block.id))
            && !around.any(|split| self.session.is_spread(split))
    }

    fn adjust(&mut self, id: BlockId, param: usize, command: Command) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let (spec, value) = (block.effect.params[param], block.values[param]);
        match command {
            Command::Turn(by) => self.session.turn(id, param, by),
            Command::TurnTo(travel) => self.session.set_travel(id, param, travel),
            Command::Type if value::is_switch(&spec) => {
                self.session.turn(id, param, 0.5 - value);
            }
            Command::Reset => self.session.reset(id, param),
            Command::Type => {
                self.editing = Some(Editing::new(id, param, &spec, value, block.notes[param]));
            }
            _ => {}
        }
    }

    /// Removes a block and selects the one that takes its place.
    fn remove(&mut self, ctx: &egui::Context, id: BlockId) {
        let index = self.session.index(id).unwrap_or(0);
        self.session.remove(id);
        let chain = self.session.chain();
        let next = chain.get(index).or(chain.last()).map(|block| block.id);
        self.selected = next.filter(|_| self.by_keyboard);
        if let Some(id) = self.selected {
            focus_on(ctx, block_widget(id));
        }
    }

    /// Selects the block that is one step away in the direction of `command`.
    fn select_neighbour(&mut self, ctx: &egui::Context, command: Command) {
        self.by_keyboard = true;
        let chain = self.session.chain();
        let from = self.selected.filter(|id| self.session.index(*id).is_some());
        let to = match (from, command) {
            (Some(id), Command::Across(side)) => lanes::across(chain, id, side).or(from),
            (Some(id), _) => lanes::along(chain, id, command == Command::Next).or(from),
            (None, Command::Previous) => chain.last().map(|block| block.id),
            (None, _) => chain.first().map(|block| block.id),
        };
        let Some(block) = to.and_then(|id| self.session.block(id)) else {
            return;
        };
        // Stay on the same control if there is one.
        let widget = match self.focused_knob(ctx) {
            Some((_, param)) if !block.effect.params.is_empty() => {
                knob_widget(block.id, param.min(block.effect.params.len() - 1))
            }
            _ => block_widget(block.id),
        };
        self.selected = Some(block.id);
        self.reveal = self.selected;
        focus_on(ctx, widget);
    }

    /// Backs out of the innermost thing.
    fn let_go(&mut self, ctx: &egui::Context) {
        if let Some((id, _)) = self.focused_knob(ctx) {
            focus_on(ctx, block_widget(id));
        } else if self.selected.is_some() {
            self.deselect(ctx);
        } else {
            self.drawer = None;
        }
    }

    fn deselect(&mut self, ctx: &egui::Context) {
        self.selected = None;
        ctx.memory_mut(|memory| {
            if let Some(focused) = memory.focused() {
                memory.surrender_focus(focused);
            }
        });
        ctx.request_repaint();
    }

    /// Tells the player why an edit was refused. Gear in the hand goes back to
    /// where the chain has it.
    fn explain<T>(&mut self, ctx: &egui::Context, result: Result<T, Error>) -> Option<T> {
        result
            .inspect_err(|error| {
                self.notify(ctx, sentence(error));
                self.stage.straighten();
            })
            .ok()
    }

    fn notify(&mut self, ctx: &egui::Context, text: String) {
        self.show(ctx, text, None);
    }

    /// Shows a message with a button.
    fn notify_with(&mut self, ctx: &egui::Context, text: String, action: NoticeAction) {
        self.show(ctx, text, Some(action));
    }

    fn show(&mut self, ctx: &egui::Context, text: String, action: Option<NoticeAction>) {
        let until = ctx.input(|i| i.time) + NOTICE_SECONDS;
        self.notice = Some(Notice {
            text,
            until,
            action,
        });
        ctx.request_repaint();
    }

    fn update_title(&mut self, ctx: &egui::Context) {
        let mark = if self.session.is_modified() {
            "\u{2022} "
        } else {
            ""
        };
        let title = format!("{mark}{} \u{2013} Tonebench", self.document.name);
        if title != self.title {
            self.title.clone_from(&title);
            ctx.send_viewport_cmd(ViewportCommand::Title(title));
        }
    }
}

/// An error as something to read.
fn sentence(error: &dyn std::fmt::Display) -> String {
    let text = error.to_string();
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => text,
    }
}

/// The interface in a window.
struct Window {
    shell: Shell,
    restart: Rc<RefCell<Option<Restart>>>,
}

/// How to start again after closing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Restart {
    /// Audio buffer to ask for.
    pub buffer: u32,
    /// Preset to open.
    pub preset: Option<PathBuf>,
}

impl eframe::App for Window {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.shell.ui(ui);
        if let Some(dialog) = self.shell.take_dialog() {
            self.shell.files.show(ui.ctx(), dialog, &*frame);
        }
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        style::BACKDROP.to_normalized_gamma_f32()
    }

    fn on_exit(&mut self) {
        if self.shell.restarting {
            self.restart.replace(Some(Restart {
                buffer: self.shell.store.settings.buffer,
                preset: self.shell.document.path().map(Into::into),
            }));
        }
    }
}

/// What the window shows in the taskbar or the Dock. Without it, that would be the
/// logo of egui.
fn icon() -> egui::IconData {
    let png = include_bytes!("../../assets/icon.png");
    eframe::icon_data::from_png_bytes(png).unwrap_or_default()
}

/// Opens the window and runs until it is closed. Returns whether the player
/// wants to start again.
pub fn run(store: Store, preset: Option<PathBuf>) -> eframe::Result<Option<Restart>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tonebench")
            .with_app_id("tonebench")
            .with_icon(icon())
            .with_inner_size([1360.0, 820.0])
            .with_min_inner_size([760.0, 480.0]),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            surface: egui_wgpu::SurfaceConfig::LOW_LATENCY,
            wgpu_setup: stage::graphics_setup(),
            ..Default::default()
        },
        ..Default::default()
    };
    let restart = Rc::<RefCell<Option<Restart>>>::default();
    let answer = restart.clone();
    eframe::run_native(
        "Tonebench",
        options,
        Box::new(|creation| {
            let state = (creation.wgpu_render_state.as_ref()).ok_or("no usable graphics device")?;
            stage::install_renderer(state, true);
            let ctx = &creation.egui_ctx;
            let mut shell = Shell::new(ctx, store);
            shell.add_included();
            if let Some(path) = preset {
                shell.open(ctx, path);
            }
            shell.start_audio(ctx);
            shell.start_midi(ctx);
            Ok(Box::new(Window { shell, restart }))
        }),
    )?;
    Ok(answer.take())
}
