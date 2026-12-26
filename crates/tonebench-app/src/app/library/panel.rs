//! The preset library as a panel under the preset's name.

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Key, KeyboardShortcut, Layout, Modal,
    Modifiers, Rect, RichText, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui,
    UiBuilder, WidgetInfo, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};
use tonebench_engine::PresetBlock;

use super::{
    super::{
        Shell, chrome, effects,
        keys::{self, Command, shortcut},
        overlay::popup_frame,
        sentence,
        style::{self, Icon, icon_button},
    },
    NoticeAction,
    folder::{self, Entry, Kept, display_name, free_name},
    models::Gear,
};

const WIDTH: f32 = 500.0;
const ROW: f32 = 48.0;
const HEADING: f32 = 32.0;
/// Room around the list.
const EDGE: f32 = 8.0;
/// Rows that Page Up and Page Down go past.
const PAGE: isize = 8;
/// Longest preset name that can be typed, in characters.
const LONGEST_NAME: usize = 80;
/// Pedals drawn in a row.
const PICTURES: usize = 7;

/// Keys for the chosen row, which its buttons name as well.
const CHOOSE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::Enter);
const RENAME: KeyboardShortcut = KeyboardShortcut::new(Modifiers::NONE, Key::F2);
const DUPLICATE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::D);
const EXPORT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::E);
const STAR: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::L);
const DELETE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::Delete);
/// Key for the button under the list.
const IMPORT: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::I);

/// The open library.
#[derive(Default)]
pub struct Panel {
    search: String,
    /// The row that keys apply to.
    chosen: Option<Row>,
    /// Whether that row has yet to be scrolled to.
    reveal: bool,
    /// A name being typed.
    naming: Option<Naming>,
    show_deleted: bool,
    drag: Option<Drag>,
}

/// Something in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Preset(PathBuf),
    Draft(u64),
    Deleted(PathBuf),
}

/// A name being typed, in place of the row or of the whole list.
struct Naming {
    /// The preset to rename, or nothing to save a new one.
    preset: Option<PathBuf>,
    text: String,
    /// What is wrong with the name.
    problem: Option<String>,
    /// Whether the field has yet to be given the keyboard.
    opening: bool,
}

/// A row of the set list being moved.
struct Drag {
    file: String,
    /// From the top of the row to the pointer.
    grip: f32,
}

/// What the player wants done.
enum Act {
    Load(Arc<Entry>),
    Rename(Arc<Entry>),
    Duplicate(Arc<Entry>),
    Export(Arc<Entry>),
    Delete(Arc<Entry>),
    /// Into the set list or out of it.
    Star(Arc<Entry>),
    BringBack(u64),
    Forget(Arc<Kept>),
    PutBack(PathBuf),
    ShowDeleted,
    Import,
    SaveAs,
}

/// A row or heading with what it shows.
enum Item {
    Heading(&'static str),
    DeletedHeading(usize),
    /// With its place in the set list.
    Preset(Arc<Entry>, Option<usize>),
    Draft(Arc<Kept>),
    Deleted(Arc<Entry>),
}

impl Item {
    fn row(&self) -> Option<Row> {
        match self {
            Self::Heading(_) | Self::DeletedHeading(_) => None,
            Self::Preset(entry, _) => Some(Row::Preset(entry.path.clone())),
            Self::Draft(kept) => Some(Row::Draft(kept.id)),
            Self::Deleted(entry) => Some(Row::Deleted(entry.path.clone())),
        }
    }

    fn height(&self) -> f32 {
        match self {
            Self::Heading(_) | Self::DeletedHeading(_) => HEADING,
            _ => ROW,
        }
    }
}

impl Shell {
    pub(in super::super) fn library_panel(&self) -> Panel {
        Panel {
            chosen: self.document.path().map(|path| Row::Preset(path.into())),
            reveal: true,
            ..Panel::default()
        }
    }

    /// Only asks for the name of a new preset.
    pub(in super::super) fn naming_panel(&self) -> Panel {
        let is_new = self.document.path().is_none() && self.document.name == "Untitled";
        let text = if is_new {
            String::new()
        } else {
            free_name(&self.document.name, &self.library.preset_names())
        };
        Panel {
            naming: Some(Naming::new(None, text)),
            ..Panel::default()
        }
    }

    /// Points out a preset if the library is open.
    pub(super) fn show_in_panel(&mut self, path: PathBuf) {
        if let Some(super::Popup::Library(panel)) = &mut self.popup {
            panel.chosen = Some(Row::Preset(path));
            panel.reveal = true;
        }
    }

    /// Draws the library. Returns the panel unless it was closed.
    pub(in super::super) fn library_view(
        &mut self,
        ctx: &egui::Context,
        mut panel: Panel,
    ) -> Option<Panel> {
        let saves = matches!(&panel.naming, Some(naming) if naming.preset.is_none());
        let items = if saves {
            Vec::new()
        } else {
            self.items(&panel)
        };
        let mut act = None;
        let was_dragging = panel.drag.is_some();
        if was_dragging && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            panel.drag = None;
        }
        let renaming = !saves && panel.naming.is_some();
        if renaming && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            panel.naming = None;
        }
        if panel.naming.is_none() && panel.drag.is_none() {
            act = self.panel_keys(ctx, &mut panel, &items);
        }

        let id = Id::unique("library");
        let area =
            Modal::default_area(id).anchor(Align2::CENTER_TOP, vec2(0.0, chrome::BAR_HEIGHT + 6.0));
        let modal = Modal::new(id)
            .area(area)
            .backdrop_color(Color32::from_black_alpha(70))
            .frame(popup_frame(if saves { 20 } else { 0 }));
        let mut named = None;
        let response = modal.show(ctx, |ui| {
            if saves {
                named = panel
                    .naming
                    .as_mut()
                    .and_then(|naming| save_form(ui, naming));
            } else {
                ui.set_width(WIDTH);
                self.list(ui, &mut panel, &items, &mut act, &mut named);
            }
        });
        if response.should_close() {
            named = Some(Answer::Cancel);
            if !renaming {
                panel.naming = None;
                self.stay();
                return None;
            }
        }
        match named {
            Some(Answer::Accept) => self.accept_name(&mut panel),
            Some(Answer::Cancel) => {
                panel.naming = None;
                if saves {
                    self.stay();
                }
            }
            None => {}
        }
        if saves && panel.naming.is_none() {
            return None;
        }
        match act {
            Some(act) => self.act(ctx, panel, act),
            None => Some(panel),
        }
    }

    /// Everything to list, in order.
    fn items(&self, panel: &Panel) -> Vec<Item> {
        let search = panel.search.to_lowercase();
        let matches = |name: &str| {
            let name = name.to_lowercase();
            search.split_whitespace().all(|word| name.contains(word))
        };
        let set = self.library.set_list(&self.store.settings.set_list);
        let in_set = |entry: &Arc<Entry>| set.iter().any(|other| Arc::ptr_eq(entry, other));
        let mut items = Vec::new();
        let mut add = |heading: Option<&'static str>, rows: Vec<Item>| {
            if !rows.is_empty() {
                items.extend(heading.map(Item::Heading));
                items.extend(rows);
            }
        };
        let listed = (set.iter().enumerate())
            .filter(|(_, entry)| matches(&entry.name))
            .map(|(index, entry)| Item::Preset(entry.clone(), Some(index)));
        add(Some("Set list"), listed.collect());
        let others = (self.library.listing.presets.iter())
            .filter(|entry| !in_set(entry) && matches(&entry.name))
            .map(|entry| Item::Preset(entry.clone(), None));
        add(Some("Presets"), others.collect());
        let drafts = self.library.drafts().into_iter().filter(|kept| {
            let draft = kept.draft.as_ref();
            matches(draft.map_or("", |draft| &draft.preset.name))
        });
        add(Some("Unsaved edits"), drafts.map(Item::Draft).collect());
        let deleted: Vec<_> = (self.library.listing.deleted.iter())
            .filter(|entry| matches(&entry.name))
            .map(|entry| Item::Deleted(entry.clone()))
            .collect();
        if !deleted.is_empty() {
            items.push(Item::DeletedHeading(deleted.len()));
            if panel.show_deleted {
                items.extend(deleted);
            }
        }
        items
    }

    /// Handles keys that belong to the list rather than to the search field.
    fn panel_keys(
        &mut self,
        ctx: &egui::Context,
        panel: &mut Panel,
        items: &[Item],
    ) -> Option<Act> {
        let rows: Vec<(Row, &Item)> = items
            .iter()
            .filter_map(|item| Some((item.row()?, item)))
            .collect();
        let find = |row: &Row| rows.iter().position(|(other, _)| other == row);
        let mut index = panel.chosen.as_ref().and_then(find);
        let searching = !panel.search.is_empty();
        if index.is_none() && searching && !rows.is_empty() {
            // Enter takes the first match.
            index = Some(0);
        }
        let pressed = |modifiers, key| ctx.input_mut(|i| i.consume_key(modifiers, key));
        let used = |keys: KeyboardShortcut| pressed(keys.modifiers, keys.logical_key);
        let chosen = index.map(|index| rows[index].1);
        let preset = match chosen {
            Some(Item::Preset(entry, place)) => Some((entry, *place)),
            _ => None,
        };
        for (key, step) in [(Key::ArrowUp, -1), (Key::ArrowDown, 1)] {
            if pressed(Modifiers::ALT, key)
                && let Some((entry, Some(place))) = preset
            {
                self.move_in_set_list(&entry.file_name(), place.saturating_add_signed(step));
                panel.reveal = true;
            }
        }
        for (key, step) in [
            (Key::ArrowUp, -1),
            (Key::ArrowDown, 1),
            (Key::PageUp, -PAGE),
            (Key::PageDown, PAGE),
        ] {
            if pressed(Modifiers::NONE, key) && !rows.is_empty() {
                index = Some(match index {
                    Some(index) => index.saturating_add_signed(step).min(rows.len() - 1),
                    None if step > 0 => 0,
                    None => rows.len() - 1,
                });
                panel.reveal = true;
            }
        }
        panel.chosen = index.map(|index| rows[index].0.clone());

        if pressed(Modifiers::COMMAND, Key::Z)
            && let Some(action) = self.take_undo()
        {
            self.follow(ctx, action);
        }
        if used(IMPORT) {
            return Some(Act::Import);
        }
        // With another widget focused, Enter is for that one.
        let focused = ctx.memory(|memory| memory.focused());
        let at_home = focused.is_none_or(|focused| focused == search_id());
        let enter = at_home && used(CHOOSE);
        let delete = used(DELETE)
            // Deletes text otherwise.
            || !searching && pressed(Modifiers::NONE, Key::Delete);
        match chosen? {
            Item::Preset(entry, _) => {
                let entry = entry.clone();
                for (keys, act) in [
                    (RENAME, Act::Rename as fn(_) -> _),
                    (DUPLICATE, Act::Duplicate),
                    (EXPORT, Act::Export),
                    (STAR, Act::Star),
                ] {
                    if used(keys) {
                        return Some(act(entry));
                    }
                }
                match (enter, delete) {
                    (true, _) => Some(Act::Load(entry)),
                    (_, true) => Some(Act::Delete(entry)),
                    _ => None,
                }
            }
            Item::Draft(kept) if enter => Some(Act::BringBack(kept.id)),
            Item::Draft(kept) if delete => Some(Act::Forget(kept.clone())),
            Item::Deleted(entry) if enter => Some(Act::PutBack(entry.path.clone())),
            _ => None,
        }
    }

    fn list(
        &mut self,
        ui: &mut Ui,
        panel: &mut Panel,
        items: &[Item],
        act: &mut Option<Act>,
        named: &mut Option<Answer>,
    ) {
        ui.spacing_mut().item_spacing.y = 0.0;
        let above = Frame::new().inner_margin(egui::Margin {
            left: 12,
            right: 12,
            top: 12,
            bottom: 6,
        });
        above.show(ui, |ui| {
            let search = chrome::search_field(ui, &mut panel.search, "Search presets", search_id());
            if search.changed() {
                panel.chosen = None;
                panel.reveal = true;
            }
            let nothing_focused = ui.memory(|memory| memory.focused().is_none());
            if nothing_focused && panel.naming.is_none() {
                search.request_focus();
            }
            // Arrow keys move in the list, which has no focus of its own.
            if let Some(row) = &panel.chosen {
                let row = row_id(row).accesskit_id();
                ui.accesskit_node_builder(search.id, |node| node.set_active_descendant(row));
            }
        });
        let screen = ui.ctx().content_rect().height();
        let most = (screen - chrome::BAR_HEIGHT - 200.0).clamp(ROW * 3.0, ROW * 11.5);
        ScrollArea::vertical()
            .max_height(most)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if items.is_empty() {
                    self.nothing_to_list(ui, panel, act);
                } else {
                    self.rows(ui, panel, items, act, named);
                }
            });
        self.panel_footer(ui, act);
    }

    fn nothing_to_list(&self, ui: &mut Ui, panel: &Panel, act: &mut Option<Act>) {
        ui.vertical_centered(|ui| {
            ui.add_space(34.0);
            let problem = self.library.listing.problem.as_ref();
            let (title, text) = if let Some(problem) = problem {
                ("The presets cannot be listed", sentence(problem))
            } else if !panel.search.is_empty() {
                ("Nothing matches", "Try part of the name".to_owned())
            } else if !self.library.listed {
                ("Looking for presets\u{2026}", String::new())
            } else {
                let keys = keys::label(Command::Save);
                let text = format!("Save the chain on the board with {keys}");
                ("No presets yet", text)
            };
            ui.label(RichText::new(title).font(style::strong(16.0)));
            ui.add_space(4.0);
            ui.label(RichText::new(text).color(style::MUTED));
            if self.library.listed && problem.is_none() && panel.search.is_empty() {
                ui.add_space(14.0);
                if style::primary_button(ui, "Import a preset").clicked() {
                    *act = Some(Act::Import);
                }
            }
            ui.add_space(34.0);
        });
    }

    fn panel_footer(&self, ui: &mut Ui, act: &mut Option<Act>) {
        let line = Stroke::new(1.0, style::LINE);
        let top = ui.cursor().top();
        ui.painter().hline(ui.max_rect().x_range(), top, line);
        let margin = egui::Margin::symmetric(12, 6);
        Frame::new().inner_margin(margin).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_min_height(34.0);
                ui.add_space(6.0);
                let count = self.library.listing.presets.len();
                let presets = if count == 1 { "preset" } else { "presets" };
                let stepping = "Page Up and Page Down step through the set list, or through all \
                                presets if it is empty";
                ui.label(RichText::new(format!("{count} {presets}")).color(style::MUTED))
                    .on_hover_text(stepping);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let keys = shortcut(IMPORT);
                    let import = ui.button("Import\u{2026}").on_hover_ui(|ui| {
                        style::hint(ui, "Copy a preset from elsewhere to here", &keys);
                    });
                    if import.clicked() {
                        *act = Some(Act::Import);
                    }
                    let save = ui.button("Save as\u{2026}").on_hover_ui(|ui| {
                        style::hint(ui, "Save the board as a new preset", "");
                    });
                    if save.clicked() {
                        *act = Some(Act::SaveAs);
                    }
                });
            });
        });
    }

    fn rows(
        &mut self,
        ui: &mut Ui,
        panel: &mut Panel,
        items: &[Item],
        act: &mut Option<Act>,
        named: &mut Option<Answer>,
    ) {
        let total: f32 = items.iter().map(Item::height).sum();
        let (all, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), total + EDGE), Sense::hover());
        let left_right = all.shrink2(vec2(EDGE, 0.0)).x_range();
        let at = |top: f32, height: f32| {
            Rect::from_x_y_ranges(left_right, all.top() + top..=all.top() + top + height)
        };
        let pointer = ui.input(|i| i.pointer.latest_pos());
        // Set rows come first, after their heading.
        let set_count = items
            .iter()
            .filter(|item| matches!(item, Item::Preset(_, Some(_))))
            .count();
        let mut moved = None;
        if let Some(drag) = &panel.drag {
            let from = items.iter().position(
                |item| matches!(item, Item::Preset(entry, Some(_)) if entry.file_name() == drag.file),
            );
            match (from, pointer) {
                (Some(from), Some(pointer)) => {
                    let bottom = HEADING + ROW * (set_count as f32 - 1.0);
                    let top =
                        (pointer.y - drag.grip - all.top()).clamp(HEADING - 6.0, bottom + 6.0);
                    let to = ((top - HEADING) / ROW)
                        .round()
                        .clamp(0.0, set_count as f32 - 1.0);
                    moved = Some((from - 1, to as usize, top));
                }
                _ => panel.drag = None,
            }
        }
        let time = if self.stage.reduced_motion() {
            0.0
        } else {
            0.16
        };
        let pointer_moves = ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO);
        let mut top = 0.0;
        let mut dragged = None;
        for (index, item) in items.iter().enumerate() {
            let place = at(top, item.height());
            top += item.height();
            let Some(row) = item.row() else {
                heading(ui, place, item, panel.show_deleted, act);
                continue;
            };
            let id = row_id(&row);
            let mut rect = place;
            let mut number = index;
            if let Item::Preset(_, Some(_)) = item {
                // Rows make room for the dragged one, and slide into place.
                let mine = index - 1;
                let (target, time) = match moved {
                    Some((from, to, top)) if from == mine => {
                        number = to + 1;
                        (top, 0.0)
                    }
                    Some((from, to, _)) => {
                        let shift = if from < mine && mine <= to {
                            number -= 1;
                            -ROW
                        } else if to <= mine && mine < from {
                            number += 1;
                            ROW
                        } else {
                            0.0
                        };
                        (place.top() - all.top() + shift, time)
                    }
                    None => (place.top() - all.top(), time),
                };
                let slide = id.with("top");
                rect = at(ui.animate_value_with_time(slide, target, time), ROW);
            }
            if panel.reveal && panel.chosen.as_ref() == Some(&row) {
                panel.reveal = false;
                ui.scroll_to_rect(place.expand2(vec2(0.0, HEADING)), None);
            }
            if moved.is_some_and(|(from, ..)| from + 1 == index) {
                dragged = Some((item, row, rect, number));
                continue;
            }
            if ui.is_rect_visible(rect) {
                self.row(
                    ui,
                    panel,
                    item,
                    &row,
                    rect,
                    number,
                    pointer_moves,
                    act,
                    named,
                );
            }
        }
        let Some((item, row, rect, number)) = dragged else {
            return;
        };
        // In front of the others.
        let frame = style::pill();
        ui.painter().add(frame.shadow.as_shape(rect, 8));
        ui.painter().rect_filled(rect, 8, style::RAISED.to_opaque());
        ui.scroll_to_rect(rect, None);
        self.row(ui, panel, item, &row, rect, number, false, act, named);
        ui.set_cursor_icon(CursorIcon::Grabbing);
        if ui.input(|i| !i.pointer.primary_down())
            && let (Some((_, to, _)), Some(drag)) = (moved, panel.drag.take())
        {
            self.move_in_set_list(&drag.file, to);
            ui.ctx().request_repaint();
        }
    }

    #[expect(clippy::too_many_arguments)]
    fn row(
        &mut self,
        ui: &mut Ui,
        panel: &mut Panel,
        item: &Item,
        row: &Row,
        rect: Rect,
        number: usize,
        pointer_moves: bool,
        act: &mut Option<Act>,
        named: &mut Option<Answer>,
    ) {
        let look = Look::of(self, item);
        // A search shows only some of the set list, so there is no order to change.
        let movable = matches!(item, Item::Preset(_, Some(_)))
            && panel.search.is_empty()
            && !look.renaming(panel, row);
        let sense = if movable {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let response = ui.interact(rect, row_id(row), sense);
        if response.hovered() && pointer_moves && panel.drag.is_none() && panel.naming.is_none() {
            panel.chosen = Some(row.clone());
        }
        let chosen = panel.chosen.as_ref() == Some(row);
        response.widget_info(|| WidgetInfo::labeled(Role::ListBoxOption, true, &look.name));
        ui.accesskit_node_builder(response.id, |node| {
            node.set_selected(chosen);
            node.set_description(look.description());
        });
        if response.drag_started()
            && let (Item::Preset(entry, _), Some(pointer)) = (item, response.interact_pointer_pos())
        {
            panel.drag = Some(Drag {
                file: entry.file_name(),
                grip: pointer.y - rect.top(),
            });
        }
        if response.clicked() && panel.naming.is_none() {
            *act = Some(match item {
                Item::Draft(kept) => Act::BringBack(kept.id),
                Item::Deleted(entry) => Act::PutBack(entry.path.clone()),
                Item::Preset(entry, _) => Act::Load(entry.clone()),
                Item::Heading(_) | Item::DeletedHeading(_) => return,
            });
        }

        let painter = ui.painter();
        if chosen {
            painter.rect_filled(rect, 8, style::PRESSED);
        }
        if look.current {
            let bar = Rect::from_center_size(
                pos2(rect.left() + 1.5, rect.center().y),
                vec2(3.0, ROW - 22.0),
            );
            painter.rect_filled(bar, 2, style::ACCENT);
        }
        let left = rect.left() + 38.0;
        let number_at = pos2(rect.left() + 21.0, rect.center().y);
        match item {
            Item::Preset(_, Some(_)) => {
                let number = number.to_string();
                let color = if look.current {
                    style::ACCENT
                } else {
                    style::MUTED
                };
                painter.text(
                    number_at,
                    Align2::CENTER_CENTER,
                    number,
                    style::strong(13.0),
                    color,
                );
            }
            Item::Draft(_) => {
                painter.circle_stroke(number_at, 3.5, Stroke::new(1.5, style::ACCENT));
            }
            _ => {}
        }

        let naming = panel.naming.as_mut();
        if let Some(naming) = naming.filter(|naming| naming.is_for(row)) {
            let place = Rect::from_min_max(
                pos2(left - 8.0, rect.top() + 5.0),
                rect.max - vec2(8.0, 5.0),
            );
            let mut ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(place)
                    .layout(Layout::left_to_right(Align::Center)),
            );
            *named = named.take().or(name_field(&mut ui, naming, "New name"));
            return;
        }

        let actions = self.actions(item);
        let mut right = rect.right() - 12.0;
        if chosen && panel.drag.is_none() {
            let place = Rect::from_min_max(rect.min, rect.max - vec2(6.0, 0.0));
            let mut ui = ui.new_child(
                UiBuilder::new()
                    .max_rect(place)
                    .layout(Layout::right_to_left(Align::Center)),
            );
            ui.spacing_mut().item_spacing.x = 0.0;
            for (icon, label, keys, wanted) in actions {
                if icon_button(&mut ui, icon, label, &keys, true).clicked() {
                    *act = Some(wanted);
                    // Back to the search field, so that keys work on.
                    ui.memory_mut(|memory| memory.request_focus(search_id()));
                }
            }
            right = ui.cursor().right() - 6.0;
        } else {
            right -= pictures(ui, pos2(right, rect.center().y), &look.effects) + 8.0;
        }
        look.paint(ui, pos2(left, rect.center().y), right);
    }

    /// Buttons of a row, from right to left.
    fn actions(&self, item: &Item) -> Vec<(Icon, &'static str, String, Act)> {
        match item {
            Item::Preset(entry, place) => {
                let entry = || entry.clone();
                let delete = (Icon::Bin, "Delete", shortcut(DELETE), Act::Delete(entry()));
                if entry().contents.is_err() {
                    return vec![delete];
                }
                let (icon, label) = match place {
                    Some(_) => (Icon::Starred, "Take out of the set list"),
                    None => (Icon::Star, "Add to the set list"),
                };
                vec![
                    delete,
                    (
                        Icon::Export,
                        "Export",
                        shortcut(EXPORT),
                        Act::Export(entry()),
                    ),
                    (
                        Icon::Copy,
                        "Duplicate",
                        shortcut(DUPLICATE),
                        Act::Duplicate(entry()),
                    ),
                    (
                        Icon::Pencil,
                        "Rename",
                        shortcut(RENAME),
                        Act::Rename(entry()),
                    ),
                    (icon, label, shortcut(STAR), Act::Star(entry())),
                ]
            }
            Item::Draft(kept) => vec![
                (
                    Icon::Bin,
                    "Drop these edits",
                    shortcut(DELETE),
                    Act::Forget(kept.clone()),
                ),
                (
                    Icon::Undo,
                    "Bring back",
                    shortcut(CHOOSE),
                    Act::BringBack(kept.id),
                ),
            ],
            Item::Deleted(entry) => vec![(
                Icon::Undo,
                "Put back",
                shortcut(CHOOSE),
                Act::PutBack(entry.path.clone()),
            )],
            Item::Heading(_) | Item::DeletedHeading(_) => Vec::new(),
        }
    }

    /// Does what was asked for. Returns the panel if it stays open.
    fn act(&mut self, ctx: &egui::Context, mut panel: Panel, act: Act) -> Option<Panel> {
        ctx.request_repaint();
        match act {
            Act::Load(entry) => {
                if self.document.next_path() == Some(&entry.path) && !self.session.is_modified() {
                    return None;
                }
                self.load_entry(ctx, &entry);
                // Stays to show what is wrong.
                let opened = self.document.next_path() == Some(&entry.path);
                return (!opened).then_some(panel);
            }
            Act::BringBack(id) => {
                self.bring_back(ctx, id);
                return None;
            }
            Act::SaveAs => return Some(self.naming_panel()),
            Act::Rename(entry) => {
                if entry.contents.is_ok() {
                    let naming = Naming::new(Some(entry.path.clone()), entry.name.clone());
                    panel.naming = Some(naming);
                }
            }
            Act::Duplicate(entry) => self.duplicate_entry(entry.path.clone()),
            Act::Export(entry) => self.start_export(ctx, &entry),
            Act::Delete(entry) => self.delete_entry(&entry),
            Act::Star(entry) => {
                self.toggle_in_set_list(&entry.file_name());
                panel.reveal = true;
            }
            Act::Forget(kept) => {
                self.forget(kept.id);
                if let Ok(draft) = &kept.draft {
                    let text = format!("Dropped the edits to {}", draft.preset.name);
                    self.notify_with(ctx, text, NoticeAction::Keep(draft.clone()));
                }
            }
            Act::PutBack(path) => self.follow(ctx, NoticeAction::PutBack(path)),
            Act::ShowDeleted => panel.show_deleted = !panel.show_deleted,
            Act::Import => self.start_import(ctx),
        }
        Some(panel)
    }

    /// Uses the typed name if it is free. Otherwise suggests one that is.
    fn accept_name(&mut self, panel: &mut Panel) {
        let Some(naming) = &mut panel.naming else {
            return;
        };
        let Some(name) = display_name(&naming.text) else {
            naming.problem = Some("Type a name first".to_owned());
            naming.opening = true;
            return;
        };
        let presets = self.library.listing.presets.iter();
        let others = presets.filter(|entry| Some(&entry.path) != naming.preset.as_ref());
        let taken: Vec<_> = others.map(|entry| entry.name.clone()).collect();
        let free = free_name(&name, &taken);
        if free != name {
            naming.problem = Some(format!("{name} is taken. This one is free."));
            naming.text = free;
            naming.opening = true;
            return;
        }
        match panel.naming.take().and_then(|naming| naming.preset) {
            Some(path) => self.rename_entry(path, name),
            None => self.save_new(&name),
        }
    }

    fn toggle_in_set_list(&mut self, file: &str) {
        let list = &mut self.store.settings.set_list;
        match list.iter().position(|other| other == file) {
            Some(index) => {
                list.remove(index);
            }
            None => list.push(file.to_owned()),
        }
        self.store.save();
    }

    /// Moves a preset to a place among those of the set list that exist.
    fn move_in_set_list(&mut self, file: &str, to: usize) {
        let list = &self.store.settings.set_list;
        let present = self.library.set_list(list);
        let mut order: Vec<_> = present.iter().map(|entry| entry.file_name()).collect();
        // Deleted presets may come back.
        let missing: Vec<_> = (list.iter())
            .filter(|name| !order.contains(name))
            .cloned()
            .collect();
        order.retain(|name| name != file);
        order.insert(to.min(order.len()), file.to_owned());
        order.extend(missing);
        if *list != order {
            self.store.settings.set_list = order;
            self.store.save();
        }
    }
}

/// How a row looks.
struct Look {
    name: String,
    /// Below the name.
    detail: String,
    broken: bool,
    current: bool,
    edited: bool,
    effects: Vec<&'static tonebench_dsp::Descriptor>,
}

impl Look {
    fn of(shell: &Shell, item: &Item) -> Self {
        let mut look = Self {
            name: String::new(),
            detail: String::new(),
            broken: false,
            current: false,
            edited: false,
            effects: Vec::new(),
        };
        let mut blocks: &[PresetBlock] = &[];
        let mut before = String::new();
        let mut wrong = None;
        match item {
            Item::Heading(_) | Item::DeletedHeading(_) => {}
            Item::Preset(entry, _) => {
                look.name.clone_from(&entry.name);
                look.current = shell.document.path() == Some(&entry.path);
                look.edited = look.current && shell.session.is_modified();
                let mut presets = shell.library.listing.presets.iter();
                let is_twin =
                    |other: &&Arc<Entry>| other.name == entry.name && other.path != entry.path;
                if presets.any(|other| is_twin(&other)) {
                    // Copied here by hand, so only the file tells them apart.
                    before = entry.file_name();
                }
                match &entry.contents {
                    Ok((preset, _)) => blocks = &preset.blocks,
                    Err(error) => wrong = Some(error),
                }
            }
            Item::Draft(kept) => {
                before = ago(kept.id);
                match &kept.draft {
                    Ok(draft) => {
                        look.name.clone_from(&draft.preset.name);
                        blocks = &draft.preset.blocks;
                    }
                    Err(error) => {
                        "Unsaved edits".clone_into(&mut look.name);
                        wrong = Some(error);
                    }
                }
            }
            Item::Deleted(entry) => {
                look.name.clone_from(&entry.name);
                before = folder::deleted_at(&entry.path).map(ago).unwrap_or_default();
                if let Ok((preset, _)) = &entry.contents {
                    blocks = &preset.blocks;
                }
            }
        }
        collect_effects(blocks, &mut look.effects);
        let names: Vec<_> = look.effects.iter().map(|effect| effect.name).collect();
        let after = match wrong {
            Some(error) => format!("Cannot be read: {error}"),
            None if names.is_empty() => "Empty".to_owned(),
            None => names.join(", "),
        };
        look.broken = wrong.is_some();
        look.detail = if before.is_empty() {
            after
        } else {
            format!("{before} \u{b7} {after}")
        };
        look
    }

    fn renaming(&self, panel: &Panel, row: &Row) -> bool {
        (panel.naming.as_ref()).is_some_and(|naming| naming.is_for(row))
    }

    fn description(&self) -> String {
        let mut text = self.detail.clone();
        if self.current {
            text.insert_str(0, "On the board. ");
        }
        if self.edited {
            text.insert_str(0, "Edited. ");
        }
        text
    }

    fn paint(&self, ui: &Ui, left_middle: egui::Pos2, right: f32) {
        let painter = ui.painter();
        let line = |text: &str, font, color, width: f32| {
            let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(20.0));
            painter.layout_job(job)
        };
        let egui::Pos2 { x: left, y: middle } = left_middle;
        let edited =
            painter.layout_no_wrap("Edited".to_owned(), style::regular(11.5), style::ACCENT);
        let room = right
            - left
            - if self.edited {
                edited.size().x + 10.0
            } else {
                0.0
            };
        let name = line(&self.name, style::strong(14.0), style::TEXT, room);
        let color = if self.broken {
            style::DANGER
        } else {
            style::MUTED
        };
        let detail = line(&self.detail, style::regular(11.5), color, right - left);
        let name_at = pos2(left, middle - name.size().y);
        if self.edited {
            let at = pos2(
                left + name.size().x + 10.0,
                middle - (name.size().y + edited.size().y) / 2.0,
            );
            painter.galley(at, edited, style::ACCENT);
        }
        painter.galley(name_at, name, style::TEXT);
        painter.galley(pos2(left, middle + 2.0), detail, color);
    }
}

fn collect_effects(blocks: &[PresetBlock], found: &mut Vec<&'static tonebench_dsp::Descriptor>) {
    for block in blocks {
        found.extend(effects::find(&block.effect));
        collect_effects(&block.a, found);
        collect_effects(&block.b, found);
    }
}

/// Draws the first pedals of a chain, ending at `right_middle`. Returns the width.
fn pictures(
    ui: &Ui,
    right_middle: egui::Pos2,
    effects: &[&'static tonebench_dsp::Descriptor],
) -> f32 {
    const STEP: f32 = 20.0;
    let shown = effects.len().min(PICTURES);
    let painter = ui.painter();
    let mut width = 0.0;
    if effects.len() > shown {
        let text = format!("+{}", effects.len() - shown);
        let at = Align2::RIGHT_CENTER;
        let text = painter.text(right_middle, at, text, style::regular(11.0), style::MUTED);
        width = text.width() + 6.0;
    }
    for effect in effects[..shown].iter().rev() {
        let center = right_middle - vec2(width + STEP / 2.0, 0.0);
        let place = Rect::from_center_size(center, vec2(STEP - 4.0, 27.0));
        super::super::pictures::paint(painter, place, &Gear::from(*effect));
        width += STEP;
    }
    width
}

fn heading(ui: &mut Ui, rect: Rect, item: &Item, open: bool, act: &mut Option<Act>) {
    let at = pos2(rect.left() + 8.0, rect.bottom() - 7.0);
    let font = style::strong(11.5);
    match item {
        Item::Heading(text) => {
            (ui.painter()).text(at, Align2::LEFT_BOTTOM, text, font, style::MUTED);
        }
        Item::DeletedHeading(count) => {
            let response = ui.interact(rect, Id::unique("deleted presets"), Sense::click());
            let text = format!("Recently deleted ({count})");
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, open, &text));
            let color = if response.hovered() || response.has_focus() {
                Color32::WHITE
            } else {
                style::MUTED
            };
            let text = (ui.painter()).text(at, Align2::LEFT_BOTTOM, text, font, color);
            let icon = if open { Icon::Down } else { Icon::Right };
            let place = Rect::from_center_size(
                pos2(text.right() + 12.0, text.center().y),
                vec2(16.0, 16.0),
            );
            style::paint_icon(ui.painter(), place, icon, color);
            if response.has_focus() {
                let ring = Stroke::new(1.5, style::ACCENT);
                ui.painter().rect_stroke(rect, 8, ring, StrokeKind::Inside);
            }
            if response.clicked() {
                *act = Some(Act::ShowDeleted);
            }
        }
        _ => {}
    }
}

fn row_id(row: &Row) -> Id {
    match row {
        Row::Preset(path) => Id::unique(("preset", path)),
        Row::Draft(id) => Id::unique(("draft", id)),
        Row::Deleted(path) => Id::unique(("deleted", path)),
    }
}

fn search_id() -> Id {
    Id::unique("search presets")
}

/// How long ago a time in milliseconds since 1970 was.
fn ago(time: u64) -> String {
    let minutes = folder::now().saturating_sub(time) / 60_000;
    let (count, unit) = match minutes {
        0 => return "Just now".to_owned(),
        1..60 => (minutes, "minute"),
        60..1440 => (minutes / 60, "hour"),
        _ => (minutes / 1440, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

enum Answer {
    Accept,
    Cancel,
}

impl Naming {
    fn new(preset: Option<PathBuf>, text: String) -> Self {
        Self {
            preset,
            text,
            problem: None,
            opening: true,
        }
    }

    fn is_for(&self, row: &Row) -> bool {
        let path: Option<&Path> = self.preset.as_deref();
        matches!(row, Row::Preset(other) if Some(other.as_path()) == path)
    }
}

fn save_form(ui: &mut Ui, naming: &mut Naming) -> Option<Answer> {
    ui.set_width(340.0);
    ui.label(RichText::new("Save preset").font(style::strong(16.0)));
    ui.add_space(6.0);
    let mut answer = name_field(ui, naming, "Name");
    ui.add_space(12.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if style::primary_button(ui, "Save").clicked() {
                answer = Some(Answer::Accept);
            }
            if ui.button("Cancel").clicked() {
                answer = Some(Answer::Cancel);
            }
        });
    });
    answer
}

/// A field for a name, with what is wrong with it beside or below.
fn name_field(ui: &mut Ui, naming: &mut Naming, label: &str) -> Option<Answer> {
    let id = Id::unique("preset name");
    // A popup that is only being measured cannot take the keyboard yet.
    if naming.opening && !ui.is_sizing_pass() {
        naming.opening = false;
        ui.memory_mut(|memory| memory.request_focus(id));
        let mut state = egui::text_edit::TextEditState::default();
        let end = CCursor::new(naming.text.chars().count());
        let range = CCursorRange::two(CCursor::new(0), end);
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), id);
    }
    // Before the field sees it and lets go of the keyboard.
    let focused = ui.memory(|memory| memory.has_focus(id));
    let enter = focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter));
    let problem = naming.problem.as_ref().map(|problem| {
        let text = RichText::new(problem).font(style::regular(11.5));
        text.color(style::ACCENT)
    });
    let beside = ui.layout().is_horizontal();
    let width = if beside && problem.is_some() {
        ui.available_width() * 0.45
    } else {
        ui.available_width()
    };
    let frame = Frame::new()
        .fill(Color32::from_rgb(10, 10, 11))
        .stroke(Stroke::new(1.0, style::ACCENT.gamma_multiply(0.7)))
        .corner_radius(8)
        .inner_margin(egui::Margin::symmetric(8, 7));
    let field = frame.show(ui, |ui| {
        let edit = TextEdit::singleline(&mut naming.text)
            .id(id)
            .font(style::strong(14.0))
            .hint_text("Name this preset")
            .char_limit(LONGEST_NAME)
            .frame(Frame::NONE)
            .desired_width(width - 18.0);
        ui.add(edit).accessible_name(label)
    });
    if field.inner.changed() {
        naming.problem = None;
    }
    if let Some(problem) = problem {
        let label = ui.label(problem);
        ui.accesskit_node_builder(label.id, |node| {
            node.set_live(egui::accesskit::Live::Polite);
        });
    }
    if enter {
        return Some(Answer::Accept);
    }
    // Clicking elsewhere abandons a new name in the list.
    let left = beside && field.inner.lost_focus();
    left.then_some(Answer::Cancel)
}
