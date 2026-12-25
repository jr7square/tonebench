//! What floats in front of the board: value readouts, tools for the selected
//! pedal, dialogs and messages. Also the invisible widgets that make the gear
//! reachable for the keyboard and screen readers.

use eframe::egui::{
    self, Align2, Area, Color32, CursorIcon, EventFilter, Frame, Id, Key, Margin, Modal, Order,
    Rect, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
    accesskit::{Action, ActionData, Toggled},
    pos2,
    text::CCursorRange,
    vec2,
};
use tonebench_dsp::ParamSpec;
use tonebench_engine::BlockId;

use super::{
    Shell, block_widget, chrome,
    document::Popup,
    focus_on,
    keys::{self, Command, HELP},
    knob_widget,
    style::{self, Icon, icon_button, key_cap},
    value,
};
use crate::{gear, scene::PartKind};

/// Distance between gear and what belongs to it.
const GAP: f32 = 10.0;

/// A value being typed.
pub struct Editing {
    id: BlockId,
    param: usize,
    text: String,
    /// Set until the field has been shown, holding whether to select its text.
    opening: Option<bool>,
    wrong: bool,
}

impl Editing {
    /// Starts from the current value, ready to be typed over.
    pub fn new(id: BlockId, param: usize, spec: &ParamSpec, value: f32) -> Self {
        Self {
            id,
            param,
            text: value::format(spec, value),
            opening: Some(true),
            wrong: false,
        }
    }
}

impl Shell {
    /// Starts typing a value when a digit is pressed.
    pub(super) fn start_typing(&mut self, ctx: &egui::Context, id: BlockId, param: usize) {
        if self.editing.is_some() {
            return;
        }
        let is_number =
            |text: &str| text.starts_with(|c: char| c.is_ascii_digit() || "+-.".contains(c));
        let text = ctx.input_mut(|i| {
            let mut typed = String::new();
            i.events.retain(|event| match event {
                egui::Event::Text(text) if !typed.is_empty() || is_number(text) => {
                    typed.push_str(text);
                    false
                }
                _ => true,
            });
            typed
        });
        if !text.is_empty() {
            self.editing = Some(Editing {
                id,
                param,
                text,
                opening: Some(false),
                wrong: false,
            });
        }
    }

    /// Adds a widget for every block and control. They draw nothing.
    pub(super) fn gear_widgets(&mut self, ui: &mut Ui, clear: Rect) {
        let ctx = ui.ctx().clone();
        let ui = &ui.new_child(egui::UiBuilder::new().max_rect(clear));
        let filter = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: true,
            tab: false,
        };
        let chain = self.session.chain().to_vec();
        for (index, block) in chain.iter().enumerate() {
            let Some(rect) = self.stage.block_rect(block.id) else {
                continue;
            };
            let id = block_widget(block.id);
            ui.interact(rect, id, Sense::focusable_noninteractive());
            ctx.accesskit_node_builder(id, |node| {
                node.set_role(Role::Switch);
                node.set_label(format!(
                    "{}, {} of {}",
                    block.effect.name,
                    index + 1,
                    chain.len()
                ));
                node.set_toggled(if block.bypassed {
                    Toggled::False
                } else {
                    Toggled::True
                });
                node.add_action(Action::Click);
            });
            let mut clicked = false;
            ctx.input_mut(|i| {
                i.consume_accesskit_action_requests(id, |request| {
                    clicked |= request.action == Action::Click;
                    request.action == Action::Click
                });
            });
            if clicked {
                self.session.commit();
                self.session.set_bypassed(block.id, !block.bypassed);
                self.session.commit();
                ctx.request_repaint();
            }
            for (param, spec) in block.effect.params.iter().enumerate() {
                let Some(rect) = self.stage.knob_rect(block.id, param) else {
                    continue;
                };
                let id = knob_widget(block.id, param);
                ui.interact(rect, id, Sense::focusable_noninteractive());
                self.describe_knob(&ctx, id, block.id, param, spec, block.values[param]);
            }
        }
        if let Some(focused) = ctx.memory(|memory| memory.focused())
            && self.focus(&ctx).is_some()
        {
            ctx.memory_mut(|memory| memory.set_focus_lock_filter(focused, filter));
        }
    }

    fn describe_knob(
        &mut self,
        ctx: &egui::Context,
        widget: Id,
        id: BlockId,
        param: usize,
        spec: &ParamSpec,
        value: f32,
    ) {
        ctx.accesskit_node_builder(widget, |node| {
            node.set_role(Role::Slider);
            node.set_label(spec.name);
            node.set_value(value::format(spec, value));
            node.set_numeric_value(f64::from(value));
            node.set_min_numeric_value(f64::from(spec.min));
            node.set_max_numeric_value(f64::from(spec.max));
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        });
        let mut new = None;
        ctx.input_mut(|i| {
            i.consume_accesskit_action_requests(widget, |request| {
                let turned = |by| Some(spec.from_travel(spec.to_travel(value) + by));
                new = match (&request.action, &request.data) {
                    (Action::Increment, _) => turned(0.05),
                    (Action::Decrement, _) => turned(-0.05),
                    (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                        Some(*value as f32)
                    }
                    (Action::SetValue, Some(ActionData::Value(text))) => value::parse(spec, text),
                    _ => return false,
                };
                true
            });
        });
        if let Some(value) = new {
            self.session.commit();
            self.session.set_value(id, param, value);
            self.session.commit();
            ctx.request_repaint();
        }
    }

    pub(super) fn overlays(&mut self, ui: &Ui, clear: Rect) {
        let ctx = ui.ctx().clone();
        if let Some((effect, on_board)) = self.stage.carried() {
            if !on_board {
                carried_picture(&ctx, effect);
            }
            return;
        }
        if self.session.chain().is_empty() {
            self.empty_board(&ctx, clear);
            return;
        }
        self.tapes(ui, clear);
        if self.stage.is_dragging() {
            return;
        }
        if let Some(id) = self.selected
            && let Some(rect) = self.stage.block_rect(id)
        {
            let painter = ui.painter_at(clear);
            let focused_block = self.by_keyboard && self.focused_knob(&ctx).is_none();
            let strength = if focused_block { 1.0 } else { 0.5 };
            let ring = Stroke::new(2.0, style::ACCENT.gamma_multiply(strength));
            painter.rect_stroke(rect.expand(7.0), 14, ring, StrokeKind::Middle);
            self.tools(&ctx, id, rect, clear);
        }
        self.readout(ui, &ctx, clear);
    }

    fn empty_board(&mut self, ctx: &egui::Context, clear: Rect) {
        let area = Area::new(Id::unique("empty"))
            .fixed_pos(clear.center())
            .pivot(Align2::CENTER_CENTER)
            .order(Order::Middle);
        area.show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                ui.set_width(300.0);
                ui.label(RichText::new("An empty board").font(style::strong(20.0)));
                ui.add_space(2.0);
                let hint = if self.drawer.is_some() {
                    "Drag gear here from the left"
                } else {
                    "Add your first pedal to get started"
                };
                ui.label(RichText::new(hint).color(style::MUTED));
                if self.drawer.is_none() {
                    ui.add_space(12.0);
                    if style::primary_button(ui, "Add gear").clicked() {
                        self.toggle_drawer(None);
                    }
                }
            });
        });
    }

    /// Buttons for the selected block, under it.
    fn tools(&mut self, ctx: &egui::Context, id: BlockId, rect: Rect, clear: Rect) {
        const HEIGHT: f32 = 42.0;
        let Some(block) = self.session.block(id) else {
            return;
        };
        let bypassed = block.bypassed;
        let middle = rect.center().x;
        let below = rect.bottom() + GAP + 7.0;
        let lowest = clear.bottom() - HEIGHT - GAP;
        let above = rect.top() - HEIGHT - GAP - 7.0;
        let top = if below > lowest && above >= clear.top() {
            above
        } else {
            below.min(lowest)
        };
        if rect.bottom() < clear.top() || rect.top() > clear.bottom() {
            return;
        }
        let mut command = None;
        let area = Area::new(Id::unique("tools"))
            .fixed_pos(pos2(middle, top))
            .pivot(Align2::CENTER_TOP)
            .constrain_to(clear.shrink(6.0))
            .order(Order::Middle);
        area.show(ctx, |ui| {
            style::pill().inner_margin(Margin::same(4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    let power = if bypassed { "Switch on" } else { "Bypass" };
                    for (icon, label, keys, wanted) in [
                        (Icon::Power, power, "Space", Command::Bypass),
                        (Icon::Swap, "Swap", "S", Command::Swap),
                        (Icon::Bin, "Remove", "Del", Command::Remove),
                    ] {
                        if icon_button(ui, icon, label, keys, true).clicked() {
                            command = Some(wanted);
                        }
                    }
                });
            });
        });
        if let Some(command) = command {
            self.run(ctx, command);
        }
    }

    /// The value of the control under the pointer, or else of the focused one.
    fn readout(&mut self, ui: &Ui, ctx: &egui::Context, clear: Rect) {
        let focused = self.focused_knob(ctx);
        let edited = (self.editing.as_ref()).map(|editing| (editing.id, editing.param));
        let hovered = self.stage.hovered_knob();
        let Some((id, param)) = edited.or(hovered).or(focused) else {
            return;
        };
        let Some((block, knob)) = (self.session.block(id)).zip(self.stage.knob_rect(id, param))
        else {
            self.editing = None;
            return;
        };
        let (Some(spec), Some(&value)) = (block.effect.params.get(param), block.values.get(param))
        else {
            self.editing = None;
            return;
        };
        if !clear.intersects(knob) {
            return;
        }
        if self.by_keyboard && focused == Some((id, param)) {
            let ring = Stroke::new(2.0, style::ACCENT);
            let radius = knob.width() / 2.0 + 5.0;
            (ui.painter_at(clear)).circle_stroke(knob.center(), radius, ring);
        }
        // It can only be clicked once the control has been, so that it does not
        // get in the way of the controls it covers.
        let clickable = edited.is_some() || focused == Some((id, param));
        let above = knob.top() - GAP - 48.0 >= clear.top();
        let (position, pivot) = if above {
            (knob.center_top() - vec2(0.0, GAP), Align2::CENTER_BOTTOM)
        } else {
            (knob.center_bottom() + vec2(0.0, GAP), Align2::CENTER_TOP)
        };
        let area = Area::new(Id::unique("readout"))
            .fixed_pos(position)
            .pivot(pivot)
            .constrain_to(clear.shrink(6.0))
            .interactable(clickable)
            .fade_in(false)
            .order(Order::Foreground);
        let mut start = false;
        let mut finished = None;
        area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::symmetric(12, 7));
            let response = frame.show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_width(84.0);
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let name = RichText::new(spec.name).font(style::regular(11.0));
                    ui.label(name.color(style::MUTED));
                    match &mut self.editing {
                        Some(editing) => finished = value_field(ui, spec, editing),
                        None => {
                            let text = value::format(spec, value);
                            ui.label(RichText::new(text).font(style::strong(16.0)));
                        }
                    }
                });
            });
            if clickable && self.editing.is_none() {
                let response = response.response.interact(Sense::CLICK);
                start = response.clicked();
                response.on_hover_cursor(CursorIcon::Text);
            }
        });
        if start {
            self.editing = Some(Editing::new(id, param, spec, value));
            ctx.request_repaint();
        }
        if let Some(entered) = finished {
            self.editing = None;
            if let Some(value) = entered {
                self.session.commit();
                self.session.set_value(id, param, value);
                self.session.commit();
            }
            // Back to the control, to go on with the keyboard.
            focus_on(ctx, knob_widget(id, param));
            ctx.request_repaint();
        }
    }

    pub(super) fn popups(&mut self, ctx: &egui::Context) {
        match self.popup.take() {
            None => {}
            Some(Popup::Help) => {
                if !self.help(ctx) {
                    self.popup = Some(Popup::Help);
                }
            }
            Some(Popup::Audio(panel)) => {
                if let Some(panel) = self.audio_panel(ctx, panel) {
                    self.popup = Some(Popup::Audio(panel));
                }
            }
            Some(Popup::Library(panel)) => {
                if let Some(panel) = self.library_view(ctx, panel) {
                    self.popup = Some(Popup::Library(panel));
                }
            }
            Some(Popup::Unsaved(leave)) => {
                if !self.session.is_modified() {
                    // Saved or undone in the meantime.
                    self.leave_anyway(ctx, leave);
                    return;
                }
                let question = Question {
                    title: format!("Save changes to {}?", self.document.name),
                    text: if self.files.library().is_some() {
                        "Otherwise they are kept with your presets, under Unsaved edits."
                    } else {
                        "They will be lost otherwise."
                    },
                    yes: "Save",
                    no: Some("Don't save"),
                };
                match question.ask(ctx) {
                    None => self.popup = Some(Popup::Unsaved(leave)),
                    Some(Answer::Yes) => self.save_and_leave(ctx, leave),
                    Some(Answer::No) => self.leave_anyway(ctx, leave),
                    Some(Answer::Cancel) => self.stay(),
                }
            }
            Some(Popup::Overwrite(replacing)) => {
                let question = Question {
                    title: format!("Replace {}?", replacing.file_name()),
                    text: "A different file with this name is already there.",
                    yes: "Replace",
                    no: None,
                };
                match question.ask(ctx) {
                    None => self.popup = Some(Popup::Overwrite(replacing)),
                    Some(Answer::Yes) => self.overwrite(ctx, replacing),
                    Some(Answer::No | Answer::Cancel) => self.stay(),
                }
            }
        }
    }

    /// Returns whether it was closed.
    fn help(&mut self, ctx: &egui::Context) -> bool {
        let modal = Modal::new(Id::unique("help")).frame(popup_frame(26));
        let response = modal.show(ctx, |ui| {
            ui.set_width(660.0);
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keyboard shortcuts").font(style::strong(18.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = icon_button(ui, Icon::Close, "Close", "Esc", true).clicked();
                });
            });
            ui.add_space(10.0);
            ui.columns(2, |columns| {
                for (index, (heading, rows)) in HELP.iter().enumerate() {
                    let ui = &mut columns[index % 2];
                    ui.label(RichText::new(*heading).color(style::ACCENT));
                    ui.add_space(2.0);
                    for (keys, action) in *rows {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            let left = ui.cursor().left();
                            for (index, key) in keys.iter().enumerate() {
                                if index > 0 {
                                    ui.add_space(3.0);
                                }
                                for cap in key.split('+') {
                                    let cap = if cap == "CMD" {
                                        keys::command_name()
                                    } else {
                                        cap
                                    };
                                    key_cap(ui, cap);
                                }
                            }
                            let used = ui.cursor().left() - left;
                            ui.add_space((150.0 - used).max(8.0));
                            ui.label(*action);
                        });
                    }
                    ui.add_space(14.0);
                }
            });
            ui.separator();
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let mut reduced = self.stage.reduced_motion();
                if ui.checkbox(&mut reduced, "Reduce motion").changed() {
                    self.stage.set_reduced_motion(reduced);
                    self.store.settings.reduced_motion = reduced;
                    self.store.save();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.weak("Hold Shift while turning or scrolling for fine control");
                });
            });
            close
        });
        let toggled = ctx.input(|i| i.key_pressed(Key::F1) || i.key_pressed(Key::Questionmark));
        let just_opened = ctx.memory(|memory| memory.top_modal_layer().is_none());
        response.inner || response.should_close() || toggled && !just_opened
    }

    pub(super) fn show_notice(&mut self, ctx: &egui::Context, clear: Rect, now: f64) {
        let Some(notice) = &self.notice else {
            return;
        };
        let left = notice.until - now;
        if left <= 0.0 {
            self.notice = None;
            return;
        }
        ctx.request_repaint_after_secs(left as f32);
        let area = Area::new(Id::unique("notice"))
            .fixed_pos(pos2(clear.center().x, clear.bottom() - 18.0))
            .pivot(Align2::CENTER_BOTTOM)
            .order(Order::Tooltip);
        let mut dismissed = false;
        let mut followed = false;
        area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::symmetric(14, 6));
            frame.show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.set_min_height(34.0);
                    let label = ui.label(&notice.text);
                    ctx.accesskit_node_builder(label.id, |node| {
                        node.set_live(egui::accesskit::Live::Polite);
                    });
                    if let Some(action) = &notice.action {
                        let text = RichText::new(action.label()).font(style::strong(13.5));
                        followed = ui.button(text.color(style::ACCENT)).clicked();
                    }
                    dismissed = icon_button(ui, Icon::Close, "Dismiss", "", true).clicked();
                });
            });
        });
        if followed || dismissed {
            let action = self.notice.take().and_then(|notice| notice.action);
            if let Some(action) = action.filter(|_| followed) {
                self.follow(ctx, action);
            }
        }
    }

    pub(super) fn set_cursor(&self, ctx: &egui::Context) {
        if self.stage.carried().is_some() {
            ctx.set_cursor_icon(CursorIcon::Grabbing);
            return;
        }
        if !self.pointer.on_board() || self.popup.is_some() {
            return;
        }
        let Some(hover) = self.stage.hover() else {
            return;
        };
        ctx.set_cursor_icon(match self.stage.part(hover) {
            Some(PartKind::Knob { .. }) => CursorIcon::ResizeVertical,
            Some(PartKind::Footswitch { .. }) => CursorIcon::PointingHand,
            _ if hover.active => CursorIcon::Grabbing,
            _ => CursorIcon::Grab,
        });
    }
}

/// Edits a value. Returns the result once finished, which is `None` inside if
/// it was abandoned.
fn value_field(ui: &mut Ui, spec: &ParamSpec, editing: &mut Editing) -> Option<Option<f32>> {
    let id = Id::unique("value");
    let opening = editing.opening.take();
    if let Some(select) = opening {
        ui.memory_mut(|memory| memory.request_focus(id));
        let end = editing.text.chars().count();
        let start = if select { 0 } else { end };
        let mut state = egui::text_edit::TextEditState::default();
        let range = CCursorRange::two(
            egui::text::CCursor::new(start),
            egui::text::CCursor::new(end),
        );
        state.cursor.set_char_range(Some(range));
        state.store(ui.ctx(), id);
    }
    let color = if editing.wrong {
        style::DANGER
    } else {
        Color32::WHITE
    };
    let field = TextEdit::singleline(&mut editing.text)
        .id(id)
        .font(style::strong(16.0))
        .text_color(color)
        .align(Align2::CENTER_CENTER)
        .frame(Frame::NONE)
        .desired_width(84.0);
    let response = ui.add(field).accessible_name(spec.name);
    response.widget_info(|| WidgetInfo::text_edit(true, "", &editing.text, spec.name));
    if response.changed() {
        editing.wrong = false;
    }
    let (enter, escape) = ui.input(|i| (i.key_pressed(Key::Enter), i.key_pressed(Key::Escape)));
    if escape {
        return Some(None);
    }
    if opening.is_some() || !(enter || response.lost_focus()) {
        return None;
    }
    match value::parse(spec, &editing.text) {
        Some(value) => Some(Some(value)),
        None if enter => {
            editing.wrong = true;
            response.request_focus();
            None
        }
        None => Some(None),
    }
}

/// Follows the pointer while gear has not reached the board.
fn carried_picture(ctx: &egui::Context, effect: &'static tonebench_dsp::Descriptor) {
    let Some(position) = ctx.input(|i| i.pointer.latest_pos()) else {
        return;
    };
    let layer = egui::LayerId::new(Order::Tooltip, Id::unique("carried"));
    let painter = ctx.layer_painter(layer);
    let rect = Rect::from_center_size(position, vec2(84.0, 110.0));
    chrome::thumbnail(&painter, rect, gear::face(effect));
}

struct Question {
    title: String,
    text: &'static str,
    yes: &'static str,
    no: Option<&'static str>,
}

enum Answer {
    Yes,
    No,
    Cancel,
}

impl Question {
    fn ask(&self, ctx: &egui::Context) -> Option<Answer> {
        let modal = Modal::new(Id::unique("question")).frame(popup_frame(22));
        let response = modal.show(ctx, |ui| {
            ui.set_width(340.0);
            ui.label(RichText::new(&self.title).font(style::strong(16.0)));
            ui.label(RichText::new(self.text).color(style::MUTED));
            ui.add_space(16.0);
            let mut answer = None;
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let yes = style::primary_button(ui, self.yes);
                let nothing_focused = ui.memory(|memory| memory.focused().is_none());
                if nothing_focused {
                    yes.request_focus();
                }
                if yes.clicked() {
                    answer = Some(Answer::Yes);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(Answer::Cancel);
                }
                if let Some(no) = self.no {
                    ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                        let text = RichText::new(no).color(style::DANGER);
                        if ui.button(text).clicked() {
                            answer = Some(Answer::No);
                        }
                    });
                }
            });
            answer
        });
        let cancelled = response.should_close().then_some(Answer::Cancel);
        response.inner.or(cancelled)
    }
}

pub(super) fn popup_frame(margin: i8) -> Frame {
    style::pill()
        .corner_radius(style::ROUND)
        .inner_margin(Margin::same(margin))
}
