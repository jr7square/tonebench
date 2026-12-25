//! The top bar and the gear drawer.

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
const GROUP_HEIGHT: f32 = 38.0;

/// The open gear drawer.
#[derive(Default)]
pub struct Drawer {
    search: String,
    goal: Goal,
    /// Whether the search field has yet to be given the keyboard.
    grab_focus: bool,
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
            && !self.open_groups.contains(&block.effect.kind)
        {
            // Most swaps are for another one of the same kind.
            self.open_groups.push(block.effect.kind);
        }
        self.drawer = match &self.drawer {
            Some(drawer) if drawer.goal.is_like(goal) => None,
            _ => Some(Drawer {
                search: String::new(),
                goal,
                grab_focus: true,
            }),
        };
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
        let about = (self.drawer.as_ref())
            .and_then(|drawer| drawer.goal.block())
            .map(|id| self.session.block(id).map(|block| block.effect));
        if matches!(about, Some(None)) {
            // The block it is about is gone.
            self.drawer = None;
        }
        let Some(drawer) = &mut self.drawer else {
            return;
        };
        let (about_id, about) = about.flatten().map_or(("", ""), |e| (e.id, e.name));
        let groups = &mut self.open_groups;
        let mut close = false;
        let mut chosen = None;
        let mut picked_up = None;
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
                            ui.weak(format!("Replaces {about}"));
                        }
                        Goal::Parallel { .. } => {
                            ui.heading("In parallel");
                            ui.weak(format!("Plays alongside {about}"));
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
            let matches = matching(&drawer.search, |effect| match drawer.goal {
                Goal::Add => true,
                Goal::Swap(_) => effect.id != about_id && effect.id != SPLIT.id,
                Goal::Parallel { .. } => effect.id != SPLIT.id,
            });
            let adding = drawer.goal == Goal::Add;
            if entered {
                chosen = matches.first().copied();
            }
            if matches.is_empty() {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| ui.weak("Nothing matches"));
            }
            ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                let searching = !drawer.search.trim().is_empty();
                for group in matches.chunk_by(|a, b| a.kind == b.kind) {
                    let kind = group[0].kind;
                    let is_open = searching || groups.contains(&kind);
                    if group_row(ui, kind, group.len(), is_open).clicked() && !searching {
                        if is_open {
                            groups.retain(|open| *open != kind);
                        } else {
                            groups.push(kind);
                        }
                    }
                    if !is_open {
                        continue;
                    }
                    for effect in group {
                        let row = gear_row(ui, effect, adding);
                        if row.clicked() {
                            chosen = Some(*effect);
                        }
                        if row.drag_started() && adding {
                            picked_up = Some(*effect);
                        }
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
        if let Some(effect) = picked_up {
            self.pick_up(ui.ctx(), effect);
        }
        match (chosen, goal) {
            (Some(effect), Goal::Swap(id)) => {
                self.session.commit();
                self.session.replace(id, effect);
                self.session.commit();
                self.drawer = None;
                self.choose_file(ui.ctx(), id);
            }
            (Some(effect), Goal::Parallel { with, spread }) => {
                self.drawer = None;
                self.add_in_parallel(ui.ctx(), with, effect, spread);
            }
            (Some(effect), Goal::Add) => self.add_after_selection(ui.ctx(), effect, None),
            (None, _) => {}
        }
    }
}

/// Effects that are `wanted` and that every word of `search` says something
/// about, by kind. The plain one of each kind comes first, then those that follow
/// a well-known pedal, by name. When searching, what is called or is a kind of
/// what was typed comes before what only mentions it.
fn matching(search: &str, wanted: impl Fn(&Descriptor) -> bool) -> Vec<&'static Descriptor> {
    let search = search.to_lowercase();
    let has_all = |text: String| {
        let text = text.to_lowercase();
        search.split_whitespace().all(|word| text.contains(word))
    };
    let mut found: Vec<_> = effects::all()
        .filter(|effect| wanted(effect))
        .filter_map(|effect| {
            let inspired = effect.inspired_by.unwrap_or_default();
            let title = format!("{} {} {inspired}", effect.name, effect.kind.plural());
            let is_close = has_all(title.clone());
            (is_close || has_all(format!("{title} {}", effect.about))).then_some((effect, is_close))
        })
        .collect();
    // A whole kind moves up with its best match, so that kinds stay together.
    let close: Vec<Kind> = (found.iter().filter(|(_, is_close)| *is_close))
        .map(|(effect, _)| effect.kind)
        .collect();
    found.sort_by_cached_key(|(effect, is_close)| {
        let name = effect.name.to_lowercase();
        let is_classic = effect.inspired_by.is_some();
        let kind = effect.kind;
        (!close.contains(&kind), kind, !is_close, is_classic, name)
    });
    found.into_iter().map(|(effect, _)| effect).collect()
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
    const TEXT_LEFT: f32 = 102.0;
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
    super::pictures::paint(ui.painter(), picture, effect);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_words_in_any_order() {
        let names = |search| -> Vec<_> {
            let found = matching(search, |_| true);
            found.iter().map(|effect| effect.id).collect()
        };
        assert!(names("eq para").contains(&"eq"));
        assert!(names("PARAMETRIC").contains(&"eq"));
        assert!(names("no such pedal").is_empty());
        // Kinds come first, and in each the plain effect before the classics.
        let fuzzes = names("fuzz");
        assert_eq!(fuzzes[0], "fuzz");
        assert!(fuzzes.contains(&"honeycomb") && fuzzes.contains(&"mammoth"));
        // Classics are found by the pedal they follow.
        assert_eq!(names("tube screamer")[0], "emerald");
        assert_eq!(names("").len(), effects::all().count());
        assert!(names("split").contains(&SPLIT.id));
        assert!(matching("parametric", |effect| effect.id != "eq").is_empty());
    }

    #[test]
    fn every_effect_is_described_and_each_kind_is_listed_once() {
        for search in ["", "drive", "a", "boss"] {
            let found = matching(search, |_| true);
            let groups = found.chunk_by(|a, b| a.kind == b.kind);
            let mut kinds: Vec<_> = groups.map(|group| group[0].kind).collect();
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
