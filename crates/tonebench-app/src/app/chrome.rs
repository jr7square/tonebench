//! The top bar and the gear drawer.

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Key, Layout, Margin, Modifiers, Panel,
    Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use tonebench_dsp::{Descriptor, Kind};
use tonebench_engine::{BlockId, SPLIT};

use super::{
    Shell,
    audio::State,
    effects,
    keys::{Command, shortcut},
    library::models::{Gear, Model, Purpose, label},
    style::{self, Icon, icon_button, paint_button, paint_icon},
};

/// Below this width, the top bar leaves out what can be reached otherwise.
const NARROW: f32 = 900.0;
/// Below this width, it also leaves out what has a key.
const TIGHT: f32 = 700.0;
/// Width that the level knobs take from the rest, and their meters.
const LEVELS: f32 = 240.0;
const METERS: f32 = 60.0;
/// Height of the top bar.
pub const BAR_HEIGHT: f32 = 50.0;
const DRAWER_WIDTH: f32 = 348.0;
/// Least height of a row, which fits its picture.
const ROW_HEIGHT: f32 = 88.0;
/// Height of a row with an amp or cab. They are all alike, so that those out of
/// sight cost nothing.
const MODEL_HEIGHT: f32 = 74.0;
const ADD_HEIGHT: f32 = 52.0;
const GROUP_HEIGHT: f32 = 38.0;
/// Where the text of a row starts, after its picture.
const TEXT_LEFT: f32 = 102.0;

/// The open gear drawer.
#[derive(Default)]
pub struct Drawer {
    search: String,
    goal: Goal,
    /// Whether the search field has yet to be given the keyboard.
    grab_focus: bool,
    /// Amps and cabs added since it was opened.
    fresh: Vec<PathBuf>,
    /// The one to scroll to.
    reveal: Option<PathBuf>,
}

#[cfg(test)]
impl Drawer {
    /// Stands in for typing.
    pub fn set_search(&mut self, text: &str) {
        text.clone_into(&mut self.search);
    }
}

/// Something the drawer lists.
#[derive(Clone, Debug)]
enum Item {
    /// An effect that needs no file.
    Effect(&'static Descriptor),
    /// An amp or cab.
    Model(Arc<Model>),
    /// Adds files for this effect to the list.
    Add(&'static Descriptor),
}

impl Item {
    fn kind(&self) -> Kind {
        match self {
            Self::Effect(effect) | Self::Add(effect) => effect.kind,
            Self::Model(model) => model.kind,
        }
    }

    /// What it puts on the board.
    fn gear(&self) -> Option<Gear> {
        match self {
            Self::Effect(effect) => Some(Gear::from(*effect)),
            Self::Model(model) => Some(Gear::from(&**model)),
            Self::Add(_) => None,
        }
    }
}

/// What is chosen in the drawer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Goal {
    /// More gear.
    #[default]
    Add,
    /// A replacement for this block.
    Swap(BlockId),
    /// Something to play alongside this block.
    Parallel {
        /// The block.
        with: BlockId,
        /// Whether to pan one left and the other right.
        spread: bool,
    },
}

impl Goal {
    /// The block it is about.
    fn block(self) -> Option<BlockId> {
        match self {
            Self::Add => None,
            Self::Swap(id) | Self::Parallel { with: id, .. } => Some(id),
        }
    }

    /// Whether it is the same but for its options.
    fn is_like(self, other: Self) -> bool {
        std::mem::discriminant(&self) == std::mem::discriminant(&other)
            && self.block() == other.block()
    }
}

impl Shell {
    pub(super) fn toggle_drawer(&mut self, goal: Goal) {
        if self.tuner.take().is_some() {
            // It covers the drawer, so whoever asks wants to see it.
            self.drawer = None;
        }
        if let Goal::Swap(id) = goal
            && let Some(block) = self.session.block(id)
        {
            let kind = self
                .model_of(id)
                .map_or(block.effect.kind, |model| model.kind);
            if !self.open_groups.contains(&kind) {
                // Most swaps are for another one of the same kind.
                self.open_groups.push(kind);
            }
        }
        self.drawer = match &self.drawer {
            Some(drawer) if drawer.goal.is_like(goal) => None,
            _ => Some(Drawer {
                reveal: match goal {
                    Goal::Swap(id) => self.model_of(id).map(|model| model.path.clone()),
                    _ => None,
                },
                goal,
                grab_focus: true,
                ..Drawer::default()
            }),
        };
    }

    /// Scrolls to an amp or cab if the drawer is open, and marks a new one.
    pub(super) fn show_in_drawer(&mut self, model: &Model, new: bool) {
        let Some(drawer) = &mut self.drawer else {
            return;
        };
        drawer.search.clear();
        drawer.reveal = Some(model.path.clone());
        if new {
            drawer.fresh.push(model.path.clone());
        }
        if !self.open_groups.contains(&model.kind) {
            self.open_groups.push(model.kind);
        }
    }

    /// The amp or cab that a block plays, if it is in the list.
    fn model_of(&self, id: BlockId) -> Option<Arc<Model>> {
        let block = self.session.block(id)?;
        let path = &block.file.as_ref()?.path;
        let models = self.library.models.as_ref()?;
        let mut same_path = models.iter().filter(|model| model.is_at(path));
        // Presets from elsewhere may have the same file in another place.
        let hash = self.session.file_hash(id);
        let same = |model: &&Arc<Model>| {
            model.effect.id == block.effect.id && hash == Some(model.sha256.as_str())
        };
        same_path
            .next()
            .or_else(|| models.iter().find(same))
            .cloned()
    }

    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        let mut command = None;
        let mut from_name = None;
        let frame = Frame::new()
            .fill(style::CHROME)
            .inner_margin(Margin::symmetric(10, 0));
        let bar = Panel::top("bar")
            .exact_size(BAR_HEIGHT)
            .frame(frame)
            .show_separator_line(false);
        let command_shift = Modifiers::COMMAND | Modifiers::SHIFT;
        let response = bar.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut button = |ui: &mut Ui, icon, label, keys: String, enabled, wanted| {
                if icon_button(ui, icon, label, &keys, enabled).clicked() {
                    command = Some(wanted);
                }
            };
            let bar = ui.max_rect();
            // The name matters more than a second way to the same thing.
            let live = self.audio.state == State::Live;
            let room = bar.width() - LEVELS - if live { METERS } else { 0.0 };
            let (narrow, tight) = (room < NARROW, room < TIGHT);
            ui.horizontal_centered(|ui| {
                let plain = |key| shortcut(Modifiers::NONE, key);
                let main = |key| shortcut(Modifiers::COMMAND, key);
                button(
                    ui,
                    Icon::Plus,
                    "Add gear",
                    plain(Key::G),
                    true,
                    Command::Gear,
                );
                divider(ui);
                if !tight {
                    let keys = main(Key::N);
                    button(ui, Icon::Page, "New preset", keys, true, Command::New);
                }
                if !narrow {
                    let keys = plain(Key::P);
                    button(ui, Icon::Folder, "Presets", keys, true, Command::Presets);
                }
                if !tight {
                    button(ui, Icon::Save, "Save", main(Key::S), true, Command::Save);
                }
                if !narrow {
                    let keys = shortcut(command_shift, Key::S);
                    button(ui, Icon::SaveAs, "Save as", keys, true, Command::SaveAs);
                }
                if !tight {
                    divider(ui);
                    let (undo, redo) = (self.session.can_undo(), self.session.can_redo());
                    button(ui, Icon::Undo, "Undo", main(Key::Z), undo, Command::Undo);
                    let keys = shortcut(command_shift, Key::Z);
                    button(ui, Icon::Redo, "Redo", keys, redo, Command::Redo);
                    divider(ui);
                }
                self.tempo_controls(ui, &plain(Key::B));
                let left = ui.cursor().left();

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let keys = plain(Key::Questionmark);
                    button(
                        ui,
                        Icon::Keyboard,
                        "Keyboard shortcuts",
                        keys,
                        true,
                        Command::Help,
                    );
                    button(
                        ui,
                        Icon::Tuner,
                        "Tuner",
                        plain(Key::T),
                        true,
                        Command::Tuner,
                    );
                    ui.add_space(6.0);
                    self.audio_status(ui);
                    let free = Rect::from_min_max(
                        pos2(left + 16.0, bar.top()),
                        pos2(ui.cursor().right() - 16.0, bar.bottom()),
                    );
                    from_name = self.preset_name(ui, bar.center().x, free);
                });
            });
        });
        let line = Stroke::new(1.0, style::LINE);
        let rect = response.response.rect;
        ui.painter().hline(rect.x_range(), rect.bottom(), line);
        if let Some(command) = command.or(from_name) {
            self.run(ui.ctx(), command);
        }
    }

    /// The name, in the middle of the window if there is room, between buttons
    /// for the neighbouring presets if they fit. Opens the library.
    fn preset_name(&self, ui: &mut Ui, middle: f32, free: Rect) -> Option<Command> {
        const GAP: f32 = 10.0;
        const STEP: f32 = 34.0;
        let steps = free.width() >= 220.0;
        let side = if steps { STEP } else { 0.0 };
        let modified = self.session.is_modified();
        let state = match modified {
            true if free.width() < 300.0 => "\u{2022}",
            true => "Edited",
            false => "",
        };
        let painter = ui.painter();
        let state = painter.layout_no_wrap(state.to_owned(), style::regular(12.0), style::ACCENT);
        // Around and after the name.
        let extra = 2.0 * GAP + 18.0 + if modified { state.size().x + GAP } else { 0.0 };
        let mut job = egui::text::LayoutJob::simple_singleline(
            self.document.name.clone(),
            style::strong(15.0),
            style::TEXT,
        );
        let room = free.width() - extra - 2.0 * side;
        job.wrap = egui::text::TextWrapping::truncate_at_width(room.max(20.0));
        let name = painter.layout_job(job);
        let width = name.size().x + extra;
        let left = (middle - width / 2.0)
            .min(free.right() - side - width)
            .max(free.left() + side);
        let rect =
            Rect::from_center_size(pos2(left + width / 2.0, free.center().y), vec2(width, STEP));
        let response = ui.interact(rect, ui.scope_id().with("name"), Sense::click());
        response.widget_info(|| {
            let edited = if modified { ", edited" } else { "" };
            WidgetInfo::labeled(
                Role::Button,
                true,
                format!("{}{edited}", self.document.name),
            )
        });
        paint_button(ui, rect, &response);
        let painter = ui.painter();
        let centered = |x: f32, height: f32| pos2(x, rect.center().y - height / 2.0);
        let state_left = left + GAP + name.size().x + GAP;
        painter.galley(centered(state_left, state.size().y), state, style::ACCENT);
        painter.galley(centered(left + GAP, name.size().y), name, style::TEXT);
        let arrow = Rect::from_center_size(
            pos2(rect.right() - GAP - 5.0, rect.center().y + 0.5),
            Vec2::splat(18.0),
        );
        paint_icon(painter, arrow, Icon::Down, style::MUTED);
        let keys = shortcut(Modifiers::NONE, Key::P);
        let response = response.on_hover_ui(|ui| style::hint(ui, "Presets", &keys));
        let mut command = response.clicked().then_some(Command::Presets);
        if !steps {
            return command;
        }
        for (icon, label, key, step, x) in [
            (
                Icon::Left,
                "Previous preset",
                "PgUp",
                -1,
                rect.left() - STEP,
            ),
            (Icon::Right, "Next preset", "PgDn", 1, rect.right()),
        ] {
            let place = Rect::from_min_size(pos2(x, rect.top()), Vec2::splat(STEP));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
            if icon_button(&mut ui, icon, label, key, true).clicked() {
                command = Some(Command::StepPreset(step));
            }
        }
        command
    }

    pub(super) fn drawer(&mut self, ui: &mut Ui) {
        let about = (self.drawer.as_ref()).and_then(|drawer| drawer.goal.block());
        if about.is_some_and(|id| self.session.block(id).is_none()) {
            // The block it is about is gone.
            self.drawer = None;
        }
        let current = about.and_then(|id| self.model_of(id));
        let about = about.and_then(|id| self.session.block(id));
        let about_name = about.map_or(String::new(), |block| match &block.file {
            Some(file) => label(&file.path),
            None => block.effect.name.to_owned(),
        });
        let about = about.map(|block| block.effect);
        let models = self.library.models.clone();
        let loading = models.is_none() && self.files.library().is_some();
        let models = models.as_deref().unwrap_or_default();
        let adding = self.library.adding > 0;
        let Some(drawer) = &mut self.drawer else {
            return;
        };
        let groups = &mut self.open_groups;
        let mut close = false;
        let mut chosen = None;
        let mut picked_up = None;
        let mut removed = None;
        let frame = Frame::new()
            .fill(style::CHROME)
            .inner_margin(Margin::symmetric(10, 12));
        let panel = Panel::left("gear")
            .exact_size(DRAWER_WIDTH)
            .resizable(false)
            .frame(frame)
            .show_separator_line(false);
        let response = panel.show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(6.0);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.add_space(2.0);
                    match drawer.goal {
                        Goal::Swap(_) => {
                            ui.heading("Swap");
                            one_line(ui, format!("Replaces {about_name}"));
                        }
                        Goal::Parallel { .. } => {
                            ui.heading("In parallel");
                            one_line(ui, format!("Plays alongside {about_name}"));
                        }
                        Goal::Add => {
                            ui.heading("Gear");
                            ui.weak("Click, or drag onto the board");
                        }
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::TOP), |ui| {
                    close = icon_button(ui, Icon::Close, "Close", "", true).clicked();
                });
            });
            ui.add_space(6.0);
            if let Goal::Parallel { spread, .. } = &mut drawer.goal {
                ui.horizontal(|ui| {
                    ui.add_space(6.0);
                    ui.checkbox(spread, "Pan one left, one right");
                });
                ui.add_space(4.0);
            }
            let search = search_field(
                ui,
                &mut drawer.search,
                "Search gear",
                Id::unique("search gear"),
            );
            if std::mem::take(&mut drawer.grab_focus) {
                search.request_focus();
            }
            let entered = search.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            if search.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
                close = true;
            }
            ui.add_space(4.0);
            let mut matches = matching(&drawer.search, models, |effect| match drawer.goal {
                Goal::Add => true,
                Goal::Swap(_) => {
                    about.is_none_or(|about| about.id != effect.id) && effect.id != SPLIT.id
                }
                Goal::Parallel { .. } => effect.id != SPLIT.id,
            });
            let searching = !drawer.search.trim().is_empty();
            if let (Goal::Swap(_), Some(about), false) = (drawer.goal, about, searching) {
                // Most swaps are for another one of the same kind.
                let wanted = current.as_ref().map_or(about.kind, |now| now.kind);
                matches.sort_by_key(|item| item.kind() != wanted);
            }
            let to_board = drawer.goal == Goal::Add;
            if entered {
                let gear = matches.iter().find(|item| !matches!(item, Item::Add(_)));
                chosen = gear.or(matches.first()).cloned();
            }
            if matches.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.weak("Nothing matches"));
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for group in matches.chunk_by(|a, b| a.kind() == b.kind()) {
                    let kind = group[0].kind();
                    let is_open = searching || groups.contains(&kind);
                    let is_gear = |item: &&Item| !matches!(item, Item::Add(_));
                    let count = group.iter().filter(is_gear).count();
                    if group_row(ui, kind, count, is_open).clicked() && !searching {
                        if is_open {
                            groups.retain(|open| *open != kind);
                        } else {
                            groups.push(kind);
                        }
                    }
                    if !is_open {
                        continue;
                    }
                    for item in group {
                        let row = match item {
                            Item::Effect(effect) => gear_row(ui, effect, to_board),
                            Item::Add(effect) => add_row(ui, effect, adding),
                            Item::Model(model) => {
                                let mark =
                                    if current.as_ref().is_some_and(|now| now.path == model.path) {
                                        Mark::Current
                                    } else if drawer.fresh.contains(&model.path) {
                                        Mark::New
                                    } else {
                                        Mark::None
                                    };
                                let row = model_row(ui, model, mark, to_board);
                                if drawer.reveal.as_ref() == Some(&model.path) {
                                    row.row.scroll_to_me(None);
                                    drawer.reveal = None;
                                }
                                if row.remove {
                                    removed = Some(model.clone());
                                }
                                row.row
                            }
                        };
                        if row.clicked() {
                            chosen = Some(item.clone());
                        }
                        if row.drag_started() && to_board {
                            picked_up = item.gear();
                        }
                    }
                    if count == 0 && !searching && !loading {
                        let text = format!("No {} yet", kind.plural().to_lowercase());
                        ui.add_space(8.0);
                        ui.vertical_centered(|ui| ui.weak(text));
                        ui.add_space(8.0);
                    }
                    ui.add_space(6.0);
                }
            });
        });
        let rect = response.response.rect;
        let line = Stroke::new(1.0, style::LINE);
        ui.painter().vline(rect.right(), rect.y_range(), line);

        let goal = drawer.goal;
        if close {
            self.drawer = None;
        }
        if let Some(gear) = picked_up {
            self.pick_up(ui.ctx(), gear);
        }
        if let Some(model) = removed {
            self.remove_model(&model);
        }
        let Some(item) = chosen else {
            return;
        };
        let Some(gear) = item.gear() else {
            if let Item::Add(effect) = item {
                let purpose = match goal {
                    Goal::Swap(id) => Purpose::Block(id),
                    Goal::Add | Goal::Parallel { .. } => Purpose::List,
                };
                self.ask_for_models(ui.ctx(), effect, purpose);
            }
            return;
        };
        match goal {
            Goal::Swap(id) => {
                let is_current = matches!((&item, &current),
                    (Item::Model(model), Some(current)) if model.path == current.path);
                let is_fine = (self.session.file_status(id)).is_none_or(|s| !s.is_problem());
                if !(is_current && is_fine) {
                    self.swap(ui.ctx(), id, &gear);
                }
                // Amps and cabs are compared by playing one after the other.
                if about.is_none_or(|about| about.id != gear.effect.id) {
                    self.drawer = None;
                }
            }
            Goal::Parallel { with, spread } => {
                self.drawer = None;
                self.add_in_parallel(ui.ctx(), with, &gear, spread);
            }
            Goal::Add => self.add_after_selection(ui.ctx(), gear),
        }
    }
}

/// Effects that are `wanted`, amps and cabs that every word of `search` says
/// something about, by kind. The plain one of each kind comes first, then those that
/// follow a well-known pedal, by name. When searching, what is called or is a kind of
/// what was typed comes before what only mentions it.
fn matching(
    search: &str,
    models: &[Arc<Model>],
    wanted: impl Fn(&Descriptor) -> bool,
) -> Vec<Item> {
    struct Match {
        item: Item,
        is_close: bool,
        /// Within its kind.
        order: (u8, String),
    }
    let search = search.to_lowercase();
    let has_all = |text: &str| search.split_whitespace().all(|word| text.contains(word));
    // Whether it matches, and closely.
    let judge = |title: &str, about: &str| {
        let is_close = has_all(title);
        let matches = is_close || has_all(&format!("{title} {}", about.to_lowercase()));
        matches.then_some(is_close)
    };
    let mut found = Vec::new();
    for effect in effects::all() {
        let (name, kind) = (effect.name, effect.kind.plural());
        if effects::file_need(effect).is_some() {
            // Not of use without a file, so its files are listed instead.
            let title = format!("add {kind} model").to_lowercase();
            if has_all(&title) {
                found.push(Match {
                    item: Item::Add(effect),
                    is_close: true,
                    order: (0, String::new()),
                });
            }
        } else if wanted(effect) {
            let inspired = effect.inspired_by.unwrap_or_default();
            let title = format!("{name} {kind} {inspired}").to_lowercase();
            found.extend(judge(&title, effect.about).map(|is_close| Match {
                item: Item::Effect(effect),
                is_close,
                order: (1 + u8::from(!inspired.is_empty()), name.to_lowercase()),
            }));
        }
    }
    for (index, model) in models.iter().enumerate() {
        found.extend(judge(&model.title, &model.about).map(|is_close| Match {
            item: Item::Model(model.clone()),
            is_close,
            // They are in order already.
            order: (1, format!("{index:08}")),
        }));
    }
    // A whole kind moves up with its best match, so that kinds stay together.
    let close: Vec<Kind> = (found.iter().filter(|found| found.is_close))
        .map(|found| found.item.kind())
        .collect();
    found.sort_by_cached_key(|found| {
        let kind = found.item.kind();
        (
            !close.contains(&kind),
            kind,
            !found.is_close,
            found.order.clone(),
        )
    });
    found.into_iter().map(|found| found.item).collect()
}

/// Quiet text that ends in dots if there is no room for all of it.
fn one_line(ui: &mut Ui, text: String) {
    ui.add(egui::Label::new(egui::RichText::new(text).weak()).truncate());
}

fn divider(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(13.0, 18.0), Sense::hover());
    let line = Stroke::new(1.0, Color32::from_white_alpha(26));
    ui.painter().vline(rect.center().x, rect.y_range(), line);
}

/// A field to search with.
pub fn search_field(ui: &mut Ui, text: &mut String, label: &str, id: Id) -> egui::Response {
    let frame = Frame::new()
        .fill(Color32::from_rgb(10, 10, 11))
        .corner_radius(8)
        .inner_margin(Margin::symmetric(10, 7));
    let field = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            let (icon, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
            paint_icon(ui.painter(), icon, Icon::Search, style::MUTED);
            let edit = TextEdit::singleline(text)
                .id(id)
                .hint_text("Search")
                .frame(Frame::NONE)
                .desired_width(f32::INFINITY);
            let response = ui.add(edit);
            response.accessible_name(label)
        })
        .inner
    });
    if field.inner.has_focus() {
        let ring = Stroke::new(1.0, style::ACCENT.gamma_multiply(0.7));
        let rect = field.response.rect;
        ui.painter().rect_stroke(rect, 8, ring, StrokeKind::Inside);
    }
    field.inner
}

/// The heading of all effects of a kind, which opens and closes them.
fn group_row(ui: &mut Ui, kind: Kind, count: usize, is_open: bool) -> egui::Response {
    let size = vec2(ui.available_width(), GROUP_HEIGHT);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(Role::DisclosureTriangle, true, is_open, kind.plural())
    });
    paint_button(ui, rect, &response);
    let painter = ui.painter();
    let icon = if is_open { Icon::Down } else { Icon::Right };
    let middle = rect.center().y;
    let arrow = Rect::from_center_size(pos2(rect.left() + 16.0, middle), Vec2::splat(18.0));
    paint_icon(painter, arrow, icon, style::MUTED);
    painter.text(
        pos2(rect.left() + 32.0, middle),
        Align2::LEFT_CENTER,
        kind.plural(),
        style::strong(13.5),
        style::TEXT,
    );
    painter.text(
        pos2(rect.right() - 12.0, middle),
        Align2::RIGHT_CENTER,
        count,
        style::regular(12.0),
        style::MUTED,
    );
    response
}

fn gear_row(ui: &mut Ui, effect: &'static Descriptor, draggable: bool) -> egui::Response {
    const PADDING: f32 = 10.0;
    let width = ui.available_width();
    let lines = |text: &str, font, color| {
        let room = width - TEXT_LEFT - PADDING;
        ui.painter().layout(text.to_owned(), font, color, room)
    };
    let mut texts = vec![lines(effect.name, style::strong(13.5), style::TEXT)];
    if let Some(pedal) = effect.inspired_by {
        let text = format!("Inspired by the {pedal}");
        texts.push(lines(&text, style::regular(11.5), style::ACCENT));
    }
    texts.push(lines(effect.about, style::regular(11.5), style::MUTED));
    let gaps = 3.0 * (texts.len() - 1) as f32;
    let height = texts.iter().map(|text| text.size().y).sum::<f32>() + gaps;

    let size = vec2(width, ROW_HEIGHT.max(height + 2.0 * PADDING));
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, effect.name));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    paint_button(ui, rect, &response);
    let picture = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, ROW_HEIGHT - 12.0),
    );
    super::pictures::paint(ui.painter(), picture, &Gear::from(effect));
    let mut at = pos2(rect.left() + TEXT_LEFT, rect.center().y - height / 2.0);
    for text in texts {
        let below = text.size().y + 3.0;
        ui.painter().galley(at, text, style::TEXT);
        at.y += below;
    }
    if draggable {
        response.on_hover_cursor(CursorIcon::Grab)
    } else {
        response
    }
}

/// What is special about an amp or cab in the list.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    /// The block that is about to be swapped plays it.
    Current,
    /// It was just added.
    New,
}

struct ModelRow {
    row: egui::Response,
    /// Whether the player wants it gone.
    remove: bool,
}

fn model_row(ui: &mut Ui, model: &Model, mark: Mark, draggable: bool) -> ModelRow {
    const END: f32 = 38.0;
    let size = vec2(ui.available_width(), MODEL_HEIGHT);
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, row) = ui.allocate_exact_size(size, sense);
    row.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, mark == Mark::Current, &model.name)
    });
    if !ui.is_rect_visible(rect) {
        return ModelRow { row, remove: false };
    }
    if mark == Mark::Current {
        let tint = style::ACCENT.gamma_multiply(0.09);
        ui.painter().rect_filled(rect, 8, tint);
    }
    paint_button(ui, rect, &row);
    let picture = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, MODEL_HEIGHT - 12.0),
    );
    super::pictures::paint(ui.painter(), picture, &Gear::from(model));

    let end = Rect::from_center_size(
        pos2(rect.right() - 4.0 - 15.0, rect.center().y),
        Vec2::splat(30.0),
    );
    // On top of the row, so that it gets the click.
    let bin = (!model.included).then(|| {
        let bin = ui.interact(end, row.id.with("remove"), Sense::click());
        let label = format!("Remove {}", model.name);
        bin.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
        bin
    });
    let pointed = row.contains_pointer() || row.has_focus();
    let shows_bin = bin
        .as_ref()
        .is_some_and(|bin| pointed || bin.hovered() || bin.has_focus());
    if let Some(bin) = bin.as_ref().filter(|_| shows_bin) {
        paint_button(ui, end, bin);
        let is_aimed_at = bin.hovered() || bin.has_focus();
        let color = if is_aimed_at {
            style::DANGER
        } else {
            style::MUTED
        };
        paint_icon(ui.painter(), end, Icon::Bin, color);
    } else if mark == Mark::Current {
        paint_icon(ui.painter(), end, Icon::Check, style::ACCENT);
    } else if mark == Mark::New {
        ui.painter().circle_filled(end.center(), 3.5, style::ACCENT);
    }

    // Two lines each at most, however long the name is.
    let keeps_end = !model.included || mark != Mark::None;
    let room = rect.width() - TEXT_LEFT - if keeps_end { END } else { 10.0 };
    let lines = |text: &str, rows, font, color| {
        let mut job = egui::text::LayoutJob::single_section(
            text.to_owned(),
            egui::TextFormat::simple(font, color),
        );
        job.wrap.max_width = room;
        job.wrap.max_rows = rows;
        ui.painter().layout_job(job)
    };
    let name = lines(&model.name, 2, style::strong(13.5), style::TEXT);
    let rows = if name.rows.len() > 1 { 1 } else { 2 };
    let about = lines(&model.about, rows, style::regular(11.5), style::MUTED);
    let height = name.size().y + 3.0 + about.size().y;
    let at = pos2(rect.left() + TEXT_LEFT, rect.center().y - height / 2.0);
    let below = at + vec2(0.0, name.size().y + 3.0);
    ui.painter().galley(at, name, style::TEXT);
    ui.painter().galley(below, about, style::MUTED);

    let remove = bin.is_some_and(|bin| {
        let bin = bin.on_hover_cursor(CursorIcon::PointingHand);
        bin.on_hover_text("Remove from the list").clicked()
    });
    let row = if draggable {
        row.on_hover_cursor(CursorIcon::Grab)
    } else {
        row
    };
    ModelRow { row, remove }
}

/// The way to more amps or cabs.
fn add_row(ui: &mut Ui, effect: &Descriptor, busy: bool) -> egui::Response {
    let need = effects::file_need(effect);
    let (name, extension) = need.map_or(("", ""), |need| (need.name, need.extension));
    let size = vec2(ui.available_width(), ADD_HEIGHT);
    let sense = if busy { Sense::hover() } else { Sense::click() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let label = format!("Add {name} model");
    response.widget_info(|| WidgetInfo::labeled(Role::Button, !busy, &label));
    if !ui.is_rect_visible(rect) {
        return response;
    }
    paint_button(ui, rect, &response);
    let painter = ui.painter();
    let tile = Rect::from_center_size(
        pos2(rect.left() + 50.0, rect.center().y),
        vec2(84.0, ADD_HEIGHT - 12.0),
    );
    painter.rect(
        tile,
        6,
        style::ACCENT.gamma_multiply(0.08),
        Stroke::new(1.0, style::ACCENT.gamma_multiply(0.45)),
        StrokeKind::Inside,
    );
    paint_icon(painter, tile, Icon::Plus, style::ACCENT);
    let title = if busy { "Adding\u{2026}" } else { "Add model" };
    let left = rect.left() + TEXT_LEFT;
    let middle = rect.center().y;
    painter.text(
        pos2(left, middle),
        Align2::LEFT_BOTTOM,
        title,
        style::strong(13.5),
        style::ACCENT,
    );
    painter.text(
        pos2(left, middle + 2.0),
        Align2::LEFT_TOP,
        format!("From your own .{extension} files"),
        style::regular(11.5),
        style::MUTED,
    );
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(items: &[Item]) -> Vec<&'static str> {
        let effects = items.iter().filter_map(|item| match item {
            Item::Effect(effect) => Some(effect.id),
            _ => None,
        });
        effects.collect()
    }

    #[test]
    fn search_matches_words_in_any_order() {
        let names = |search| ids(&matching(search, &[], |_| true));
        assert!(names("eq para").contains(&"eq"));
        assert!(names("PARAMETRIC").contains(&"eq"));
        assert!(names("no such pedal").is_empty());
        // Kinds come first, and in each the plain effect before the classics.
        let fuzzes = names("fuzz");
        assert_eq!(fuzzes[0], "fuzz");
        assert!(fuzzes.contains(&"honeycomb") && fuzzes.contains(&"mammoth"));
        // Classics are found by the pedal they follow.
        assert_eq!(names("tube screamer")[0], "emerald");
        // All but the two that are listed by their files.
        assert_eq!(names("").len(), effects::all().count() - 2);
        assert!(names("split").contains(&SPLIT.id));
        assert!(matching("parametric", &[], |effect| effect.id != "eq").is_empty());
    }

    #[test]
    fn every_effect_is_described_and_each_kind_is_listed_once() {
        for search in ["", "drive", "a", "boss"] {
            let found = matching(search, &[], |_| true);
            let groups = found.chunk_by(|a, b| a.kind() == b.kind());
            let mut kinds: Vec<_> = groups.map(|group| group[0].kind()).collect();
            let count = kinds.len();
            kinds.sort_unstable();
            kinds.dedup();
            assert_eq!(kinds.len(), count, "{search:?}");
        }
        for effect in effects::all() {
            let about = effect.about;
            assert!(about.ends_with('.'), "{}: {about}", effect.id);
            assert!((40..=220).contains(&about.len()), "{}: {about}", effect.id);
        }
    }
}
