//! The top bar.

use eframe::egui::{
    self, Align, Color32, Frame, Id, Layout, Margin, Panel, Rect, Role, Sense, Stroke, StrokeKind,
    TextEdit, Ui, Vec2, WidgetInfo, pos2, vec2,
};

use super::{
    Shell,
    audio::State,
    keys::{self, Command},
    midi::MidiState,
    style::{self, Icon, icon_button, paint_button, paint_icon},
};

/// Below this width, the top bar leaves out what can be reached otherwise.
const NARROW: f32 = 940.0;
/// Below this width, it also leaves out what has a key.
const TIGHT: f32 = 740.0;
/// Below this window width, the MIDI button yields to the preset name (still on `I`).
const VERY_TIGHT: f32 = 800.0;
/// Width that the level knobs take from the rest, and their meters.
const LEVELS: f32 = 268.0;
const METERS: f32 = 60.0;
/// Height of the top bar.
pub const BAR_HEIGHT: f32 = 50.0;

impl Shell {
    pub(super) fn top_bar(&mut self, ui: &mut Ui) {
        let mut command = None;
        let mut from_midi = None;
        let mut from_name = None;
        let frame = Frame::new()
            .fill(style::CHROME)
            .inner_margin(Margin::symmetric(10, 0));
        let bar = Panel::top("bar")
            .exact_size(BAR_HEIGHT)
            .frame(frame)
            .show_separator_line(false);
        let response = bar.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let mut button = |ui: &mut Ui, icon, label, enabled, wanted| {
                if icon_button(ui, icon, label, &keys::label(wanted), enabled).clicked() {
                    command = Some(wanted);
                }
            };
            let bar = ui.max_rect();
            // The name matters more than a second way to the same thing.
            let live = self.audio.state == State::Live;
            let room = bar.width() - LEVELS - if live { METERS } else { 0.0 };
            let (narrow, tight) = (room < NARROW, room < TIGHT);
            ui.horizontal_centered(|ui| {
                button(ui, Icon::Plus, "Add gear", true, Command::Gear);
                divider(ui);
                if !tight {
                    button(ui, Icon::Page, "New preset", true, Command::New);
                }
                if !narrow {
                    button(ui, Icon::Folder, "Presets", true, Command::Presets);
                }
                if !tight {
                    button(ui, Icon::Save, "Save", true, Command::Save);
                }
                if !narrow {
                    button(ui, Icon::SaveAs, "Save as", true, Command::SaveAs);
                }
                if !tight {
                    divider(ui);
                    let (undo, redo) = (self.session.can_undo(), self.session.can_redo());
                    button(ui, Icon::Undo, "Undo", undo, Command::Undo);
                    button(ui, Icon::Redo, "Redo", redo, Command::Redo);
                    divider(ui);
                }
                self.tempo_controls(ui, !narrow);
                let left = ui.cursor().left();

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    button(
                        ui,
                        Icon::Keyboard,
                        "Keyboard shortcuts",
                        true,
                        Command::Help,
                    );
                    button(ui, Icon::Tuner, "Tuner", true, Command::Tuner);
                    if bar.width() >= VERY_TIGHT {
                        let midi_btn = icon_button(
                            ui,
                            Icon::Midi,
                            "MIDI settings",
                            &keys::label(Command::Midi),
                            true,
                        );
                        let now = ui.input(|i| i.time);
                        let flash = self.midi_flashing(ui.ctx(), now);
                        let dot = if flash || self.midi.learning.is_some() {
                            Some(style::ACCENT)
                        } else if matches!(self.midi.state, MidiState::Connected(_)) {
                            Some(style::GOOD)
                        } else if matches!(self.midi.state, MidiState::Failed(_)) {
                            Some(style::DANGER)
                        } else {
                            None
                        };
                        if let Some(color) = dot {
                            let center =
                                pos2(midi_btn.rect.right() - 6.0, midi_btn.rect.top() + 6.0);
                            ui.painter().circle_filled(center, 3.0, color);
                        }
                        if midi_btn.clicked() {
                            from_midi = Some(Command::Midi);
                        }
                    }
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
        if let Some(command) = command.or(from_midi).or(from_name) {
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
        let keys = keys::label(Command::Presets);
        let response = response.on_hover_ui(|ui| style::hint(ui, "Presets", &keys));
        let mut command = response.clicked().then_some(Command::Presets);
        if !steps {
            return command;
        }
        for (icon, label, step, x) in [
            (Icon::Left, "Previous preset", -1, rect.left() - STEP),
            (Icon::Right, "Next preset", 1, rect.right()),
        ] {
            let place = Rect::from_min_size(pos2(x, rect.top()), Vec2::splat(STEP));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(place));
            let wanted = Command::StepPreset(step);
            if icon_button(&mut ui, icon, label, &keys::label(wanted), true).clicked() {
                command = Some(wanted);
            }
        }
        command
    }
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
