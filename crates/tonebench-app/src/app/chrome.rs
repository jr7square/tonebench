//! The top bar and the gear drawer.

use eframe::egui::{
    self, Align, Align2, Color32, CursorIcon, Frame, Id, Key, Layout, Margin, Modifiers, Panel,
    Rect, Role, ScrollArea, Sense, Stroke, StrokeKind, TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use tonebench_dsp::Descriptor;
use tonebench_engine::{BlockId, SPLIT};

use super::{
    Shell,
    audio::State,
    effects,
    keys::{Command, shortcut},
    style::{self, Icon, icon_button, paint_button, paint_icon},
};
use crate::{
    gear,
    scene::{Face, Finish, KnobStyle, PartKind},
};

/// Below this width, the top bar leaves out what can be reached otherwise.
const NARROW: f32 = 900.0;
/// Below this width, it also leaves out what has a key.
const TIGHT: f32 = 700.0;
/// Width that the levels of live audio take from the rest.
const LEVELS: f32 = 190.0;
/// Height of the top bar.
pub const BAR_HEIGHT: f32 = 50.0;
const DRAWER_WIDTH: f32 = 272.0;
const ROW_HEIGHT: f32 = 58.0;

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
            let room = bar.width() - if live { LEVELS } else { 0.0 };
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
                for effect in matches {
                    let row = gear_row(ui, effect, adding);
                    if row.clicked() {
                        chosen = Some(effect);
                    }
                    if row.drag_started() && adding {
                        picked_up = Some(effect);
                    }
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

/// Effects that are `wanted` and whose names contain every word of `search`, by
/// name.
fn matching(search: &str, wanted: impl Fn(&Descriptor) -> bool) -> Vec<&'static Descriptor> {
    let search = search.to_lowercase();
    let mut found: Vec<_> = effects::all()
        .filter(|effect| wanted(effect))
        .filter(|effect| {
            let name = effect.name.to_lowercase();
            search.split_whitespace().all(|word| name.contains(word))
        })
        .collect();
    found.sort_by_key(|effect| effect.name.to_lowercase());
    found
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

fn gear_row(ui: &mut Ui, effect: &'static Descriptor, draggable: bool) -> egui::Response {
    let size = vec2(ui.available_width(), ROW_HEIGHT);
    let sense = if draggable {
        Sense::click_and_drag()
    } else {
        Sense::click()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, effect.name));
    paint_button(ui, rect, &response);
    let picture = Rect::from_center_size(
        pos2(rect.left() + 32.0, rect.center().y),
        vec2(44.0, ROW_HEIGHT - 10.0),
    );
    thumbnail(ui.painter(), picture, gear::face(effect));
    let left = rect.left() + 66.0;
    let painter = ui.painter().with_clip_rect(rect.shrink(4.0));
    let controls = match (effects::file_need(effect), effect.params.len()) {
        _ if effect.id == SPLIT.id => "Two paths side by side".to_owned(),
        (Some(need), _) => format!("Plays a .{} file", need.extension),
        (None, 1) => "1 control".to_owned(),
        (None, count) => format!("{count} controls"),
    };
    let middle = rect.center().y;
    painter.text(
        pos2(left, middle - 1.0),
        Align2::LEFT_BOTTOM,
        effect.name,
        style::strong(13.5),
        style::TEXT,
    );
    painter.text(
        pos2(left, middle + 2.0),
        Align2::LEFT_TOP,
        controls,
        style::regular(11.5),
        style::MUTED,
    );
    if draggable {
        response.on_hover_cursor(CursorIcon::Grab)
    } else {
        response
    }
}

/// A small drawing of a piece of gear, as large as fits in `rect`.
pub fn thumbnail(painter: &egui::Painter, rect: Rect, face: &Face) {
    let scale = (rect.width() / face.size.x).min(rect.height() / face.size.y);
    let at = |offset: glam::Vec2| rect.center() + vec2(offset.x, offset.y) * scale;
    let body = Rect::from_center_size(rect.center(), vec2(face.size.x, face.size.y) * scale);
    let corner = (face.corner * scale).max(2.0);
    let shade = Color32::from_black_alpha(120);
    painter.rect_filled(body.translate(vec2(0.0, 1.5)), corner, shade);
    painter.rect_filled(body, corner, finish_color(face.finish));
    let edge = Stroke::new(1.0, Color32::from_white_alpha(46));
    painter.rect_stroke(body, corner, edge, StrokeKind::Inside);
    for part in &face.parts {
        let center = at(part.center);
        match &part.kind {
            PartKind::Knob { radius, style, .. } => {
                let (cap, mark) = match style {
                    KnobStyle::Fluted => (Color32::from_gray(26), Color32::WHITE),
                    KnobStyle::Bakelite => (Color32::from_rgb(52, 30, 20), Color32::WHITE),
                    KnobStyle::Metal => (Color32::from_gray(190), Color32::from_gray(30)),
                    KnobStyle::Cream => (Color32::from_rgb(232, 218, 184), Color32::from_gray(40)),
                };
                let radius = radius * scale;
                painter.circle_filled(center, radius, cap);
                let line = [center, center - vec2(0.0, radius * 0.9)];
                painter.line_segment(line, Stroke::new(1.0, mark));
            }
            PartKind::Toggle { radius, .. } => {
                painter.circle_filled(center, radius * 0.6 * scale, Color32::from_gray(120));
                let tip = center - vec2(0.0, radius * 0.7 * scale);
                painter.circle_filled(tip, radius * 0.3 * scale, Color32::from_gray(225));
            }
            PartKind::Trace {
                points,
                width,
                color,
            } => {
                let line = points.iter().map(|point| at(part.center + *point));
                let stroke = Stroke::new((width * scale).max(1.0), linear(*color));
                painter.line(line.collect(), stroke);
            }
            PartKind::Footswitch { radius } => {
                painter.circle_filled(center, radius * scale, Color32::from_gray(184));
            }
            PartKind::Led { radius, color } => {
                let color = linear(*color);
                painter.circle_filled(center, (radius * scale).max(1.2), color);
            }
            PartKind::Plate {
                size,
                corner,
                finish,
                ..
            } => {
                let plate = Rect::from_center_size(center, vec2(size.x, size.y) * scale);
                painter.rect_filled(plate, corner * scale, finish_color(*finish));
            }
            PartKind::Screw { .. } | PartKind::Jack { .. } | PartKind::Label { .. } => {}
        }
    }
}

fn finish_color(finish: Finish) -> Color32 {
    linear(match finish {
        Finish::PowderCoat(color)
        | Finish::MetalFlake(color)
        | Finish::BrushedMetal(color)
        | Finish::Tolex(color)
        | Finish::GrilleCloth(color) => color,
    })
}

fn linear(color: glam::Vec3) -> Color32 {
    egui::Rgba::from_rgb(color.x, color.y, color.z).into()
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
        assert_eq!(names("").len(), effects::all().count());
        assert!(names("split").contains(&SPLIT.id));
        assert!(matching("parametric", |effect| effect.id != "eq").is_empty());
    }
}
