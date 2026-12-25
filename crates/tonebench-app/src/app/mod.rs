//! The desktop application: a window with the board in it, and the chrome
//! around it.
//!
//! [`Shell`] is the whole interface without a window, so that it can be drawn
//! and tested offscreen. The player's edits go to a [`session::Session`], which
//! owns history and the engine; [`stage::Stage`] shows the result.

pub mod audio;
mod audio_panel;
mod chrome;
mod document;
pub mod effects;
pub mod files;
pub mod keys;
pub mod latency;
pub mod library;
pub mod meters;
pub mod offscreen;
mod overlay;
pub mod pointer;
pub mod session;
pub mod settings;
pub mod silent;
pub mod stage;
pub mod style;
mod tape;
#[cfg(test)]
mod tests;
pub mod value;
pub mod view;

use std::{
    cell::RefCell,
    path::{Path, PathBuf},
    rc::Rc,
};

use eframe::{
    egui::{self, Id, Pos2, Rect, Ui, ViewportCommand},
    egui_wgpu,
};
use tonebench_dsp::Descriptor;
use tonebench_engine::{BlockId, Error, MAX_BLOCKS};

use self::{
    audio::Audio,
    chrome::Drawer,
    document::{Document, Popup},
    effects::engine,
    files::{Dialog, Files},
    keys::Command,
    library::{Library, NoticeAction},
    meters::Meters,
    overlay::Editing,
    pointer::{BoardEvent, Pointer},
    session::Session,
    settings::Store,
    silent::Silent,
    stage::Stage,
};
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
    meters: Meters,
    /// Runs the engine while there is no live audio.
    silent: Option<Silent>,
    stage: Stage,
    pointer: Pointer,
    /// Where the tapes of the last frame are, which are not part of the board.
    tapes: Vec<Rect>,
    files: Files,
    library: Library,
    document: Document,
    drawer: Option<Drawer>,
    popup: Option<Popup>,
    selected: Option<BlockId>,
    /// Whether the player is getting around by keyboard, which needs clearer
    /// marks than the pointer does.
    by_keyboard: bool,
    editing: Option<Editing>,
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
            meters: Meters::default(),
            silent: Some(Silent::start(processor)),
            files: Files::start(ctx, store.folder.clone()),
            library: Library::default(),
            store,
            stage,
            pointer: Pointer::default(),
            tapes: Vec::new(),
            document: Document::default(),
            drawer: Some(Drawer::default()),
            popup: None,
            selected: None,
            by_keyboard: false,
            editing: None,
            notice: None,
            dialog: None,
            reveal: None,
            last_frame: None,
            collect_at: None,
            title: String::new(),
            restarting: false,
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
        self.guard_closing(&ctx);
        self.take_dropped_files(&ctx);
        self.watch_levels(&ctx, now);

        // The board goes behind the chrome, but is drawn once this frame's
        // input has been handled.
        let area = ui.max_rect();
        let board_shape = ui.painter().add(egui::Shape::Noop);
        self.top_bar(ui);
        self.drawer(ui);
        let clear = ui.available_rect_before_wrap();
        self.stage.set_area(area, clear, ctx.pixels_per_point());

        self.handle_keys(&ctx);
        self.handle_pointer(ui, clear, now);
        self.handle_carry(&ctx, clear);
        self.apply_intents(&ctx);
        self.stage.show(self.session.chain());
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
        let moving = self.stage.step(elapsed as f32, pointer);
        self.last_frame = moving.then_some(now);
        if moving {
            ctx.request_repaint();
        }

        let highlight = self.focused_knob(&ctx).filter(|_| self.by_keyboard);
        self.stage.set_focus(highlight);
        self.stage.compose();
        if let Some(id) = self.reveal.take() {
            self.stage.reveal(id);
            ctx.request_repaint();
        }
        ui.painter().set(board_shape, self.stage.paint(area));

        self.gear_widgets(ui, clear);
        self.overlays(ui, clear);
        self.popups(&ctx);
        self.show_notice(&ctx, clear, now);
        self.set_cursor(&ctx);
        self.update_title(&ctx);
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
        let blocked = self.popup.is_some() || self.stage.carried().is_some();
        let layer = ui.layer_id();
        let is_board = |position: Pos2| {
            !blocked
                && clear.contains(position)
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
            let pressed = matches!(
                event,
                BoardEvent::Input(Input::Pressed(_) | Input::DoubleClicked(_))
            );
            if pressed {
                self.by_keyboard = false;
                self.session.commit();
                self.editing = None;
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
                self.selected = self.stage.hover().map(|hover| hover.id);
            }
        }
    }

    fn apply_intents(&mut self, ctx: &egui::Context) {
        for intent in self.stage.intents() {
            match intent {
                Intent::Insert { to } => {
                    let index = to.index;
                    if let Some((id, effect)) = self.stage.take_dropped() {
                        self.add(ctx, id, effect, index, None);
                    }
                }
                Intent::Move { id, to } => self.session.move_to(id, to.index),
                Intent::SetKnob { id, param, travel } => {
                    self.session.set_travel(id, param, travel);
                }
                Intent::SetBypassed { id, bypassed } => self.session.set_bypassed(id, bypassed),
                Intent::Select(id) => self.selected = id,
                Intent::GestureEnded => self.session.commit(),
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

    fn add(
        &mut self,
        ctx: &egui::Context,
        id: BlockId,
        effect: &'static Descriptor,
        index: usize,
        file: Option<&Path>,
    ) {
        self.session.commit();
        if let Err(error) = self.session.insert(id, effect, index) {
            self.notify(ctx, sentence(&error));
            return;
        }
        match file {
            Some(file) => {
                self.session.set_file(id, file);
                self.remember_folder(file);
            }
            None => self.choose_file(ctx, id),
        }
        self.session.commit();
        self.selected = Some(id);
        self.reveal = Some(id);
        ctx.request_repaint();
    }

    /// Adds an effect after the selected block, or at the end. If it needs a
    /// file and none is given, asks for one.
    fn add_after_selection(
        &mut self,
        ctx: &egui::Context,
        effect: &'static Descriptor,
        file: Option<&Path>,
    ) {
        let index = (self.selected)
            .and_then(|id| self.session.index(id))
            .map_or(MAX_BLOCKS, |index| index + 1);
        match self.session.new_id() {
            Ok(id) => self.add(ctx, id, effect, index, file),
            Err(error) => self.notify(ctx, sentence(&error)),
        }
    }

    fn pick_up(&mut self, ctx: &egui::Context, effect: &'static Descriptor) {
        if !self.session.has_room() {
            self.notify(ctx, sentence(&Error::ChainFull));
            return;
        }
        match self.session.new_id() {
            Ok(id) => self.stage.pick_up(id, effect),
            Err(error) => self.notify(ctx, sentence(&error)),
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
                || self.pointer.held());
            if wanted {
                self.run(ctx, command);
            }
        }
        let turning =
            ctx.input(|i| i.key_down(egui::Key::ArrowUp) || i.key_down(egui::Key::ArrowDown));
        if !turning && !self.pointer.held() && self.by_keyboard {
            // Holding an arrow key is one gesture.
            self.session.commit();
        }
        if focus.is_some_and(|(id, _)| self.selected != Some(id)) {
            // Moved here with Tab or by a screen reader.
            self.selected = focus.map(|(id, _)| id);
            self.reveal = self.selected;
            self.by_keyboard = true;
        } else if ctx.input(|i| i.key_pressed(egui::Key::Tab)) {
            self.by_keyboard = true;
        }
    }

    /// Carries out a command from the keyboard or a button.
    fn run(&mut self, ctx: &egui::Context, command: Command) {
        if !matches!(command, Command::Turn(_)) {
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
            Command::Gear => self.toggle_drawer(None),
            Command::Swap => {
                if let Some(id) = block {
                    self.toggle_drawer(Some(id));
                }
            }
            Command::Audio => self.open_audio_panel(ctx),
            Command::Help => self.popup = Some(Popup::Help),
            Command::Previous => self.select_neighbour(ctx, -1),
            Command::Next => self.select_neighbour(ctx, 1),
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
            Command::Shift(places) => {
                if let Some(id) = block
                    && let Some(index) = self.session.index(id)
                {
                    self.session
                        .move_to(id, index.saturating_add_signed(places));
                    self.reveal = Some(id);
                }
            }
            Command::File => {
                if let Some(id) = block {
                    self.choose_file(ctx, id);
                }
            }
            Command::Bypass => {
                if let Some(block) = block.and_then(|id| self.session.block(id)) {
                    let (id, bypassed) = (block.id, !block.bypassed);
                    self.session.set_bypassed(id, bypassed);
                }
            }
            Command::Remove => {
                if let Some(id) = block {
                    self.remove(ctx, id);
                }
            }
            Command::Deselect => self.let_go(ctx),
        }
        if !matches!(command, Command::Turn(_)) {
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

    fn adjust(&mut self, id: BlockId, param: usize, command: Command) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let (spec, value) = (block.effect.params[param], block.values[param]);
        match command {
            Command::Turn(by) => {
                let travel = (spec.to_travel(value) + by).clamp(0.0, 1.0);
                self.session.set_travel(id, param, travel);
            }
            Command::TurnTo(travel) => self.session.set_travel(id, param, travel),
            Command::Reset => self.session.set_value(id, param, spec.default),
            Command::Type => self.editing = Some(Editing::new(id, param, &spec, value)),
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

    fn select_neighbour(&mut self, ctx: &egui::Context, step: isize) {
        self.by_keyboard = true;
        let chain = self.session.chain();
        let Some(last) = chain.len().checked_sub(1) else {
            return;
        };
        let index = match self.selected.and_then(|id| self.session.index(id)) {
            Some(index) => index.saturating_add_signed(step).min(last),
            None if step > 0 => 0,
            None => last,
        };
        let block = &chain[index];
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
        } else if self.selected.take().is_some() {
            ctx.memory_mut(|memory| {
                if let Some(focused) = memory.focused() {
                    memory.surrender_focus(focused);
                }
            });
        } else {
            self.drawer = None;
        }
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
            self.shell.files.show(ui.ctx(), dialog, frame);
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

/// Opens the window and runs until it is closed. Returns whether the player
/// wants to start again.
pub fn run(store: Store, preset: Option<PathBuf>) -> eframe::Result<Option<Restart>> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Tonebench")
            .with_app_id("tonebench")
            .with_inner_size([1360.0, 820.0])
            .with_min_inner_size([760.0, 480.0]),
        wgpu_options: egui_wgpu::WgpuConfiguration {
            surface: egui_wgpu::SurfaceConfig::LOW_LATENCY,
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
            stage::install_renderer(state);
            let ctx = &creation.egui_ctx;
            let mut shell = Shell::new(ctx, store);
            if let Some(path) = preset {
                shell.open(ctx, path);
            }
            shell.start_audio(ctx);
            Ok(Box::new(Window { shell, restart }))
        }),
    )?;
    Ok(answer.take())
}
