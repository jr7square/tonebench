//! The gear drawer: a list of sections and, right beside it, a second panel with
//! the gear of the open one or with what a search found.
//!
//! The sections stay where they are whatever is open, so that the next one is
//! always one click away. The second panel scrolls on its own and remembers how
//! far for each section. In a narrow window the list shrinks to its icons while
//! the second panel is open.

pub(super) mod catalog;
mod icons;
mod rows;

use std::{path::PathBuf, sync::Arc};

use eframe::egui::{
    self, Align, Color32, Frame, Id, Key, Label, Layout, Panel, Rect, RichText, ScrollArea, Stroke,
    Ui, UiBuilder, emath::easing, lerp, pos2, vec2,
};
use tonebench_dsp::{Descriptor, Kind};
use tonebench_engine::{BlockId, SPLIT};

use self::{
    catalog::{Item, matching, sections},
    rows::{Mark, SectionRow},
};
use super::{
    Shell,
    chrome::search_field,
    library::models::{Gear, Model, Purpose, label},
    style::{self, Icon, icon_button},
};
use crate::gear::Stomp;

/// Width of the list of sections, and of what is left of it when room is short.
const LIST: f32 = 224.0;
const RAIL: f32 = 52.0;
/// Width of the second panel.
const CONTENTS: f32 = 340.0;
/// Least width of the board beside both panels before the list gives way.
const LEAST_BOARD: f32 = 420.0;
/// Around what is in the panels.
const EDGE: f32 = 8.0;
const TITLE: f32 = 36.0;
/// Heights of what can be under the title.
const GOAL: f32 = 22.0;
const OPTION: f32 = 28.0;
const SEARCH: f32 = 42.0;
/// Heights a section may have. The largest at which all are visible is used.
const SECTION: std::ops::RangeInclusive<f32> = 24.5..=36.0;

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
    /// Whether the open section has yet to be scrolled to in the list.
    reveal_section: bool,
    /// What was searched for when the results were last drawn.
    searched: String,
    /// What the second panel showed last, which it still does while it closes.
    shown: Option<Contents>,
}

#[cfg(test)]
impl Drawer {
    /// Stands in for typing.
    pub fn set_search(&mut self, text: &str) {
        text.clone_into(&mut self.search);
    }

    /// What has been typed.
    pub fn search(&self) -> &str {
        &self.search
    }
}

/// What the second panel shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Contents {
    Section(Kind),
    /// What the search found, in all sections.
    Results,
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

    fn title(self) -> &'static str {
        match self {
            Self::Add => "Gear",
            Self::Swap(_) => "Swap",
            Self::Parallel { .. } => "In parallel",
        }
    }

    /// What a click in the second panel does.
    fn hint(self) -> &'static str {
        match self {
            Self::Add => "Click, or drag onto the board",
            Self::Swap(_) => "Click to put it in its place",
            Self::Parallel { .. } => "Click to add it alongside",
        }
    }

    /// Height of what [`Drawer::controls`] draws.
    fn controls_height(self) -> f32 {
        match self {
            Self::Add => SEARCH,
            Self::Swap(_) => GOAL + SEARCH,
            Self::Parallel { .. } => GOAL + OPTION + SEARCH,
        }
    }
}

/// What there is to choose from, and what it is for.
struct Stock {
    /// The sections, whether or not the search finds anything in them.
    sections: Vec<Kind>,
    /// Everything that matches the search and suits the goal, by section.
    items: Vec<Item>,
    /// Name of the block the goal is about.
    about: String,
    /// The amp or cab it plays.
    current: Option<Arc<Model>>,
    /// Whether amps and cabs have yet to be found.
    loading: bool,
    /// Whether more of them are being added.
    adding: bool,
}

/// What the player did in one frame.
#[derive(Default)]
struct Asked {
    close: bool,
    /// A section to open, or to close if it is open.
    section: Option<Kind>,
    /// To close the second panel.
    back: bool,
    /// To take the first of what is shown.
    first: bool,
    chosen: Option<Item>,
    picked_up: Option<Gear>,
    removed: Option<Arc<Model>>,
}

impl Shell {
    pub(super) fn toggle_drawer(&mut self, goal: Goal) {
        if self.tuner.take().is_some() {
            // It covers the drawer, so whoever asks wants to see it.
            self.drawer = None;
        }
        if (self.drawer.as_ref()).is_some_and(|drawer| drawer.goal.is_like(goal)) {
            self.drawer = None;
            return;
        }
        let mut reveal = None;
        if let Goal::Swap(id) = goal
            && let Some(block) = self.session.block(id)
        {
            // Most swaps are for another one of the same kind.
            let model = self.model_of(id);
            let kind = (model.as_ref()).map_or(block.effect.kind, |model| model.kind);
            self.open_section = Some(kind);
            reveal = model.map(|model| model.path.clone());
        }
        self.drawer = Some(Drawer {
            goal,
            reveal,
            grab_focus: true,
            reveal_section: true,
            ..Drawer::default()
        });
    }

    /// Goes to an amp or cab if the drawer is open, and marks a new one.
    pub(super) fn show_in_drawer(&mut self, model: &Model, new: bool) {
        let Some(drawer) = &mut self.drawer else {
            return;
        };
        drawer.search.clear();
        drawer.reveal = Some(model.path.clone());
        drawer.reveal_section = true;
        if new {
            drawer.fresh.push(model.path.clone());
        }
        self.open_section = Some(model.kind);
    }

    /// The amp or cab that a block plays, if it is in the list.
    pub(super) fn model_of(&self, id: BlockId) -> Option<Arc<Model>> {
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

    pub(super) fn drawer(&mut self, ui: &mut Ui) {
        let Some(mut drawer) = self.drawer.take() else {
            return;
        };
        let about = drawer.goal.block();
        if about.is_some_and(|id| self.session.block(id).is_none()) {
            // The block it is about is gone.
            return;
        }
        let stock = self.stock(&drawer);
        if (self.open_section).is_some_and(|kind| !stock.sections.contains(&kind)) {
            // It is not there any more.
            self.open_section = None;
        }
        let time = if self.stage.reduced_motion() {
            0.0
        } else {
            ui.style().animation_time
        };
        let asked = drawer.show(ui, &stock, self.open_section, time);
        if let Some(kind) = asked.section {
            let was_open = !drawer.is_searching() && self.open_section == Some(kind);
            self.open_section = (!was_open).then_some(kind);
            drawer.search.clear();
            // The player has gone elsewhere.
            drawer.reveal = None;
        }
        if asked.back {
            if !drawer.is_searching() {
                self.open_section = None;
            }
            drawer.search.clear();
        }
        let chosen = if asked.first {
            // The search may have changed since the stock was taken.
            let open = self.open_section.filter(|_| !drawer.is_searching());
            let shown = drawer.is_searching() || open.is_some();
            let items = self.stock(&drawer).items.into_iter();
            let mut items: Vec<_> = items
                .filter(|item| shown && open.is_none_or(|kind| item.kind() == kind))
                .collect();
            let gear = items.iter().position(|item| !matches!(item, Item::Add(..)));
            (!items.is_empty()).then(|| items.swap_remove(gear.unwrap_or(0)))
        } else {
            asked.chosen
        };
        let goal = drawer.goal;
        if !asked.close {
            self.drawer = Some(drawer);
        }
        if let Some(gear) = asked.picked_up {
            self.pick_up(ui.ctx(), gear);
        }
        if let Some(model) = asked.removed {
            self.remove_model(&model);
        }
        if let Some(item) = chosen {
            self.choose(ui.ctx(), goal, &item, stock.current.as_deref());
        }
    }

    fn stock(&self, drawer: &Drawer) -> Stock {
        let id = drawer.goal.block();
        let block = id.and_then(|id| self.session.block(id));
        let models = self.library.models.as_deref();
        let wanted = |effect: &Descriptor| match drawer.goal {
            Goal::Add => true,
            Goal::Swap(_) => {
                block.is_none_or(|block| block.effect.id != effect.id) && effect.id != SPLIT.id
            }
            Goal::Parallel { .. } => effect.id != SPLIT.id,
        };
        Stock {
            sections: sections(),
            items: matching(&drawer.search, models.unwrap_or_default(), wanted),
            about: block.map_or(String::new(), |block| match &block.file {
                Some(file) => label(&file.path),
                None => block.effect.name.to_owned(),
            }),
            current: id.and_then(|id| self.model_of(id)),
            loading: models.is_none() && self.files.library().is_some(),
            adding: self.library.adding > 0,
        }
    }

    /// Does what the drawer was opened for.
    fn choose(&mut self, ctx: &egui::Context, goal: Goal, item: &Item, current: Option<&Model>) {
        let Some(gear) = item.gear() else {
            if let Item::Add(effect, kind) = item {
                let purpose = match goal {
                    Goal::Swap(id) => Purpose::Block(id),
                    Goal::Add | Goal::Parallel { .. } => Purpose::List,
                };
                self.ask_for_models(ctx, effect, Stomp::of(*kind), purpose);
            }
            return;
        };
        match goal {
            Goal::Swap(id) => {
                let before = self.session.block(id).map(|block| block.effect.id);
                let is_current = matches!((item, current),
                    (Item::Model(model), Some(current)) if model.path == current.path);
                let is_fine = (self.session.file_status(id)).is_none_or(|s| !s.is_problem());
                if !(is_current && is_fine) {
                    self.swap(ctx, id, &gear);
                }
                // Amps and cabs are compared by playing one after the other.
                if before != Some(gear.effect.id) {
                    self.drawer = None;
                }
            }
            Goal::Parallel { with, spread } => {
                self.drawer = None;
                self.add_in_parallel(ctx, with, &gear, spread);
            }
            Goal::Add => self.add_after_selection(ctx, gear),
        }
    }
}

impl Drawer {
    /// The height at which its list still shows every section.
    pub fn least_height() -> f32 {
        EDGE + TITLE + SEARCH + sections().len() as f32 * SECTION.start()
    }

    fn is_searching(&self) -> bool {
        !self.search.trim().is_empty()
    }

    /// Draws both panels. The board gets its new room at once and glides there,
    /// while the second panel slides out from behind the list within `time`.
    fn show(&mut self, ui: &mut Ui, stock: &Stock, open: Option<Kind>, time: f32) -> Asked {
        let contents = if self.is_searching() {
            Some(Contents::Results)
        } else {
            open.map(Contents::Section)
        };
        let is_open = contents.is_some();
        let has_room = ui.available_width() >= LIST + CONTENTS + LEAST_BOARD;
        let slim = is_open && !has_room;
        let width = if slim { RAIL } else { LIST } + if is_open { CONTENTS } else { 0.0 };
        let panel = Panel::left("gear")
            .exact_size(width)
            .resizable(false)
            .frame(Frame::NONE)
            .show_separator_line(false);
        let mut asked = Asked::default();
        panel.show(ui, |ui| {
            let id = Id::unique("gear contents");
            let out =
                (ui.ctx()).animate_bool_with_time_and_easing(id, is_open, time, easing::cubic_out);
            let whole = ui.max_rect();
            let fullness = if has_room { 1.0 } else { 1.0 - out };
            let mut list = whole;
            list.set_width(lerp(RAIL..=LIST, fullness));
            let mut second = whole;
            second.min.x = list.right();
            second.set_width(CONTENTS * out);

            self.list(ui, list, fullness, slim, open, stock, &mut asked);
            if is_open {
                self.shown = contents;
            }
            if let Some(shown) = self.shown.filter(|_| out > 0.0) {
                // What is on its way out only looks as if it was there.
                let mut ignored = Asked::default();
                let asked = if is_open { &mut asked } else { &mut ignored };
                self.contents(ui, second, shown, slim, is_open, stock, asked);
            }
        });
        asked
    }

    /// The first panel. `fullness` goes from only the icons to all of it.
    #[expect(clippy::too_many_arguments, reason = "all of it is about one panel")]
    fn list(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        fullness: f32,
        slim: bool,
        open: Option<Kind>,
        stock: &Stock,
        asked: &mut Asked,
    ) {
        surface(ui, rect, style::CHROME);
        let inside = rect.shrink2(vec2(0.0, EDGE));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("sections").max_rect(inside));
        ui.set_clip_rect(rect);
        ui.spacing_mut().item_spacing.y = 0.0;
        // As wide as ever while the list shrinks, so that nothing in it moves.
        let mut line = |height: f32| {
            let place = ui.allocate_space(vec2(rect.width(), height)).1;
            Rect::from_min_size(place.min, vec2(LIST, height))
        };
        let title = line(TITLE);
        let controls = line(self.goal.controls_height());
        if !slim {
            let text = RichText::new(self.goal.title()).color(style::TEXT.gamma_multiply(fullness));
            let place = title.with_min_x(title.left() + EDGE + 8.0);
            put_left(&mut ui, place, text.heading());
        }
        let corner = Rect::from_center_size(
            pos2(rect.right() - RAIL / 2.0, title.center().y),
            egui::Vec2::splat(34.0),
        );
        let mut at_corner = ui.new_child(UiBuilder::new().max_rect(corner));
        asked.close = icon_button(&mut at_corner, Icon::Close, "Close", "", true).clicked();
        if !slim {
            self.controls(&mut ui, controls.shrink2(vec2(EDGE, 0.0)), stock, asked);
        }

        let kinds = &stock.sections;
        let height = (ui.available_height() / kinds.len() as f32)
            .floor()
            .clamp(*SECTION.start(), *SECTION.end());
        let searching = self.is_searching();
        let area = ScrollArea::vertical()
            .id_salt("sections")
            .auto_shrink(false);
        area.show(&mut ui, |ui| {
            for &kind in kinds {
                let is_gear = |item: &&Item| item.kind() == kind && !matches!(item, Item::Add(..));
                let is_open = !searching && open == Some(kind);
                let row = SectionRow {
                    kind,
                    count: stock.items.iter().filter(is_gear).count(),
                    is_open,
                    is_quiet: searching && !stock.items.iter().any(|item| item.kind() == kind),
                    fullness,
                };
                let row = row.show(ui, vec2(rect.width(), height));
                if row.clicked() {
                    asked.section = Some(kind);
                }
                if is_open && std::mem::take(&mut self.reveal_section) {
                    row.scroll_to_me(None);
                }
            }
        });
    }

    /// What it is for and the search, in whichever panel has room for them.
    fn controls(&mut self, ui: &mut Ui, rect: Rect, stock: &Stock, asked: &mut Asked) {
        let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
        let ui = &mut ui;
        let line = |ui: &mut Ui, height: f32| {
            let rect = ui.allocate_space(vec2(rect.width(), height)).1;
            rect.with_min_x(rect.left() + 8.0)
        };
        let text = match self.goal {
            Goal::Add => None,
            Goal::Swap(_) => Some(format!("Replaces {}", stock.about)),
            Goal::Parallel { .. } => Some(format!("Plays alongside {}", stock.about)),
        };
        if let Some(text) = text {
            let place = line(ui, GOAL);
            put_left(ui, place, RichText::new(text).weak());
        }
        if let Goal::Parallel { spread, .. } = &mut self.goal {
            let place = line(ui, OPTION);
            let mut ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(place)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            ui.checkbox(spread, "Pan one left, one right");
        }
        ui.add_space(2.0);
        let id = Id::unique("search gear");
        let search = search_field(ui, &mut self.search, "Search gear", id);
        if std::mem::take(&mut self.grab_focus) {
            search.request_focus();
        }
        if search.changed() {
            // What it finds is looked up at the start of a frame.
            ui.ctx().request_repaint();
        }
        if search.lost_focus() {
            asked.first = ui.input(|i| i.key_pressed(Key::Enter));
            asked.close |= ui.input(|i| i.key_pressed(Key::Escape));
        }
    }

    /// The second panel, as much of it as `rect` shows.
    #[expect(clippy::too_many_arguments, reason = "all of it is about one panel")]
    fn contents(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        shown: Contents,
        slim: bool,
        is_open: bool,
        stock: &Stock,
        asked: &mut Asked,
    ) {
        surface(ui, rect, style::DRAWER);
        let mut inside = rect.shrink2(vec2(0.0, EDGE));
        inside.min.x = inside.max.x - CONTENTS;
        let inside = inside.shrink2(vec2(EDGE, 0.0));
        let mut ui = ui.new_child(UiBuilder::new().id_salt("contents").max_rect(inside));
        ui.set_clip_rect(rect);
        let ui = &mut ui;
        ui.spacing_mut().item_spacing.y = 0.0;

        let title = ui.allocate_space(vec2(inside.width(), TITLE)).1;
        let (name, back) = match shown {
            Contents::Section(kind) => (kind.plural(), (Icon::Left, "Close section")),
            Contents::Results => ("Results", (Icon::Close, "Clear search")),
        };
        put_left(
            ui,
            title.with_min_x(title.left() + 8.0),
            RichText::new(name).heading(),
        );
        let corner = Rect::from_center_size(
            pos2(title.right() - 17.0, title.center().y),
            egui::Vec2::splat(34.0),
        );
        let mut at_corner = ui.new_child(UiBuilder::new().max_rect(corner));
        let button = icon_button(&mut at_corner, back.0, back.1, "", true);
        if button.clicked() {
            asked.back = true;
            if let Contents::Section(kind) = shown
                && button.has_focus()
            {
                // Whoever gets around by keyboard goes on from there.
                rows::focus_section(ui.ctx(), kind);
            }
        }
        if slim {
            let place = vec2(inside.width(), self.goal.controls_height());
            let place = ui.allocate_space(place).1;
            self.controls(ui, place, stock, asked);
        } else {
            let line = ui.allocate_space(vec2(inside.width(), GOAL)).1;
            let line = line.with_min_x(line.left() + 8.0);
            put_left(ui, line, RichText::new(self.goal.hint()).weak());
            ui.add_space(6.0);
        }

        let mut area = ScrollArea::vertical().id_salt(("gear", shown_id(shown)));
        if shown == Contents::Results && self.searched != self.search {
            // Another search starts at its best match.
            self.searched.clone_from(&self.search);
            area = area.vertical_scroll_offset(0.0);
        }
        area.auto_shrink(false).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            match shown {
                Contents::Section(kind) => {
                    let items = stock.items.iter().filter(|item| item.kind() == kind);
                    self.items(ui, items, stock, asked);
                    let mut items = stock.items.iter().filter(|item| item.kind() == kind);
                    if !stock.loading && items.all(|item| matches!(item, Item::Add(..))) {
                        nothing(ui, "Nothing else here yet");
                    }
                }
                Contents::Results if !is_open => {}
                Contents::Results => {
                    for group in stock.items.chunk_by(|a, b| a.kind() == b.kind()) {
                        rows::heading(ui, group[0].kind());
                        self.items(ui, group.iter(), stock, asked);
                        ui.add_space(6.0);
                    }
                    if stock.items.is_empty() {
                        nothing(ui, "Nothing matches");
                    }
                }
            }
        });
    }

    fn items<'a>(
        &mut self,
        ui: &mut Ui,
        items: impl Iterator<Item = &'a Item>,
        stock: &Stock,
        asked: &mut Asked,
    ) {
        let to_board = self.goal == Goal::Add;
        for item in items {
            let row = match item {
                Item::Effect(effect) => rows::gear(ui, effect, to_board),
                Item::Add(effect, kind) => rows::add(ui, effect, *kind, stock.adding),
                Item::Model(model) => {
                    let current = stock.current.as_ref();
                    let mark = if current.is_some_and(|now| now.path == model.path) {
                        Mark::Current
                    } else if self.fresh.contains(&model.path) {
                        Mark::New
                    } else {
                        Mark::None
                    };
                    let row = rows::model(ui, model, mark, to_board);
                    if self.reveal.as_ref() == Some(&model.path) {
                        row.row.scroll_to_me(None);
                        self.reveal = None;
                    }
                    if row.remove {
                        asked.removed = Some(model.clone());
                    }
                    row.row
                }
            };
            if row.gained_focus() {
                row.scroll_to_me(None);
            }
            if row.clicked() {
                asked.chosen = Some(item.clone());
            }
            if row.drag_started() && to_board {
                asked.picked_up = item.gear();
            }
        }
    }
}

/// Tells the scroll positions of sections apart.
fn shown_id(shown: Contents) -> &'static str {
    match shown {
        Contents::Section(kind) => kind.plural(),
        Contents::Results => "",
    }
}

fn surface(ui: &Ui, rect: Rect, color: Color32) {
    ui.painter()
        .with_clip_rect(rect)
        .rect_filled(rect, 0, color);
    let line = Stroke::new(1.0, style::LINE);
    let painter = ui.painter().with_clip_rect(rect.expand(1.0));
    painter.vline(rect.right(), rect.y_range(), line);
}

fn nothing(ui: &mut Ui, text: &str) {
    ui.add_space(24.0);
    ui.vertical_centered(|ui| ui.weak(text));
}

/// Text at the left of a place. It ends in dots if there is no room for all of it.
fn put_left(ui: &mut Ui, place: Rect, text: RichText) {
    let layout = Layout::left_to_right(Align::Center);
    let mut ui = ui.new_child(UiBuilder::new().max_rect(place).layout(layout));
    ui.add(Label::new(text).truncate());
}
