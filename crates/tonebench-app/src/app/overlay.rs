//! What floats in front of the board: value readouts, tools for the selected
//! pedal, dialogs and messages. Also the invisible widgets that make the gear
//! reachable for the keyboard and screen readers.

use std::borrow::Cow;

use eframe::egui::{
    self, Align2, Area, Color32, CursorIcon, EventFilter, Frame, Id, Key, Margin, Modal, Order,
    Rect, RichText, Role, Sense, Stroke, StrokeKind, TextEdit, Ui, WidgetInfo,
    accesskit::{Action, ActionData, Toggled},
    pos2,
    text::CCursorRange,
    vec2,
};
use tonebench_dsp::ParamSpec;
use tonebench_engine::{BlockId, CcMode, Lane, MidiBinding, SPLIT, Side};

use super::{
    Shell, block_widget,
    document::Popup,
    drawer::Goal,
    focus_on,
    keys::{self, Command, HELP, Shortcut},
    knob_widget,
    lanes::{self, Routed as _},
    library::models::{Gear, shorten},
    midi::LearnTarget,
    note_panel,
    notes::{self, Note},
    sentence,
    session::Block,
    style::{self, Icon, icon_button, key_cap},
    tempo,
    value::{self, Entry},
};
use crate::scene::PartKind;

/// Distance between gear and what belongs to it.
const GAP: f32 = 10.0;

/// Height of the row of tools and zoom buttons above the dashboard.
pub const STRIP: f32 = 50.0;

/// A value being typed.
pub struct Editing {
    id: BlockId,
    param: usize,
    text: String,
    /// What it was before the player changed it, if it shows a value.
    before: Option<String>,
    /// Set until the field has been shown, holding whether to select its text.
    opening: Option<bool>,
    wrong: bool,
}

impl Editing {
    /// Starts from the current value, ready to be typed over.
    pub fn new(
        id: BlockId,
        param: usize,
        spec: &ParamSpec,
        value: f32,
        note: Option<Note>,
    ) -> Self {
        let text = note.map_or_else(|| value::format(spec, value), |note| note.to_string());
        Self {
            id,
            param,
            before: Some(text.clone()),
            text,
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
                before: None,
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
        let focused = ctx.memory(|memory| memory.focused());
        for block in &chain {
            let Some(rect) = self.stage.block_rect(block.id) else {
                continue;
            };
            let id = block_widget(block.id);
            ui.interact(rect, id, Sense::focusable_noninteractive());
            ctx.accesskit_node_builder(id, |node| {
                node.set_label(spoken_place(&chain, block));
                if block.is_split() {
                    node.set_description(split_switch(block.bypassed));
                }
                node.set_role(Role::Switch);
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
                let Some(rect) = self.knob_rect(block.id, param) else {
                    continue;
                };
                let id = knob_widget(block.id, param);
                ui.interact(rect, id, Sense::focusable_noninteractive());
                self.describe_knob(&ctx, id, block, param, spec);
            }
        }
        let clicked = ctx.input(|i| {
            i.pointer
                .interact_pos()
                .filter(|_| i.pointer.any_released())
        });
        if let (Some(focused), Some(at), Some(readout)) = (focused, clicked, self.readout)
            && readout.contains(at)
        {
            // A click outside a widget takes the keyboard from it, but the
            // readout is part of its control.
            ctx.memory_mut(|memory| memory.request_focus(focused));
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
        block: &Block,
        param: usize,
        spec: &ParamSpec,
    ) {
        let (id, value) = (block.id, block.values[param]);
        let text = match self.session.note(id, param) {
            Some((note, synced)) => tempo::describe(spec, note, synced),
            None => value::format(spec, value),
        };
        let is_switch = value::is_switch(spec);
        let number = |value| f64::from(value::number(spec, value));
        ctx.accesskit_node_builder(widget, |node| {
            node.set_label(spec.name);
            if is_switch {
                node.set_role(Role::Switch);
                node.set_toggled(Toggled::from(value >= 0.5));
                node.add_action(Action::Click);
                return;
            }
            node.set_role(Role::Slider);
            node.set_value(text);
            node.set_numeric_value(number(value));
            node.set_min_numeric_value(number(spec.min));
            node.set_max_numeric_value(number(spec.max));
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            node.add_action(Action::SetValue);
        });
        let mut turned = None;
        let mut new = None;
        ctx.input_mut(|i| {
            i.consume_accesskit_action_requests(widget, |request| {
                match (&request.action, &request.data) {
                    (Action::Click, _) if is_switch => turned = Some(0.5 - value),
                    (Action::Increment, _) => turned = Some(value::COARSE),
                    (Action::Decrement, _) => turned = Some(-value::COARSE),
                    (Action::SetValue, Some(ActionData::NumericValue(number))) => {
                        let value = value::from_number(spec, *number as f32);
                        new = Some(Entry::Value(value));
                    }
                    (Action::SetValue, Some(ActionData::Value(text))) => {
                        new = value::parse_entry(spec, text);
                    }
                    _ => return false,
                }
                true
            });
        });
        if let Some(by) = turned {
            self.session.commit();
            self.session.turn(id, param, by);
            self.session.commit();
            ctx.request_repaint();
        }
        if let Some(entry) = new {
            self.enter(id, param, entry);
            ctx.request_repaint();
        }
    }

    /// Applies something the player typed, in one undo step.
    fn enter(&mut self, id: BlockId, param: usize, entry: Entry) {
        self.session.commit();
        match entry {
            Entry::Value(value) => self.session.set_value(id, param, value),
            Entry::Note(note) => self.session.set_note(id, param, Some(note)),
        }
        self.session.commit();
    }

    pub(super) fn overlays(&mut self, ui: &mut Ui, clear: Rect) {
        let ctx = ui.ctx().clone();
        if let Some((gear, on_board)) = self.stage.carried() {
            if on_board {
                self.landing_marks(ui, clear);
            } else {
                carried_picture(&ctx, gear);
            }
            return;
        }
        if self.session.chain().is_empty() {
            self.empty_board(&ctx, clear);
            self.midi_learn_banner(&ctx, clear);
            return;
        }
        self.tapes(ui, clear);
        if self.stage.is_dragging() {
            self.tempo_tags(ui, clear);
            self.landing_marks(ui, clear);
            return;
        }
        self.snapshot_bar(&ctx, clear);
        if let Some(id) = self.selected
            && let Some(rect) = self.stage.block_rect(id)
        {
            let painter = ui.painter_at(clear);
            let focused_block = self.by_keyboard && self.focused_knob(&ctx).is_none();
            let strength = if focused_block { 1.0 } else { 0.5 };
            let ring = Stroke::new(2.0, style::ACCENT.gamma_multiply(strength));
            let boxes = [Some(rect), self.stage.merge_rect(id)];
            for rect in boxes.into_iter().flatten() {
                painter.rect_stroke(rect.expand(7.0), 14, ring, StrokeKind::Middle);
            }
            // By the box of a split that can be seen.
            let mut visible = boxes.into_iter().flatten();
            if let Some(rect) = visible.find(|rect| rect.intersects(clear)) {
                self.tools(&ctx, id, rect, clear);
            }
        }
        self.tempo_tags(ui, clear);
        self.readout(ui, &ctx, clear);
        self.show_chooser(&ctx);
        self.footswitch_hint(&ctx, clear);
        self.zoom_controls(&ctx, clear);
        self.midi_learn_banner(&ctx, clear);
    }

    /// Outlines the places where gear being dragged would land.
    fn landing_marks(&self, ui: &Ui, clear: Rect) {
        // The gear is above the board, and so above the marks.
        let held = self.stage.landing_rects().map(|[_, held]| held.expand(4.0));
        let held = held.reduce(Rect::union).unwrap_or(Rect::NOTHING);
        let around = [
            Rect::everything_above(held.top()),
            Rect::everything_below(held.bottom()),
            Rect::everything_left_of(held.left()).intersect(level(held)),
            Rect::everything_right_of(held.right()).intersect(level(held)),
        ];
        for [place, _] in self.stage.landing_rects() {
            for part in around {
                let painter = ui.painter_at(clear.intersect(part));
                let place = place.expand(7.0);
                painter.rect_filled(place, 14, style::ACCENT.gamma_multiply(0.07));
                let ring = Stroke::new(2.5, style::ACCENT);
                painter.rect_stroke(place, 14, ring, StrokeKind::Middle);
            }
        }
    }

    /// Says what the footswitch of a split does, which is not what others do.
    fn footswitch_hint(&self, ctx: &egui::Context, clear: Rect) {
        let hover = self.stage.hover().filter(|hover| !hover.active);
        let Some((hover, block)) =
            hover.and_then(|hover| Some((hover, self.session.block(hover.id)?)))
        else {
            return;
        };
        let on_switch = matches!(self.stage.part(hover), Some(PartKind::Footswitch { .. }));
        let Some(rect) = self.stage.merge_rect(hover.id).filter(|_| on_switch) else {
            return;
        };
        let area = Area::new(Id::unique("footswitch"))
            .fixed_pos(rect.center_bottom() + vec2(0.0, GAP))
            .pivot(Align2::CENTER_TOP)
            .constrain_to(clear.shrink(6.0))
            .interactable(false)
            .fade_in(false)
            .order(Order::Foreground);
        area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::symmetric(12, 7));
            frame.show(ui, |ui| {
                style::hint(
                    ui,
                    split_switch(block.bypassed),
                    &keys::label(Command::Bypass),
                );
            });
        });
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
                        self.toggle_drawer(Goal::Add);
                    }
                }
            });
        });
    }

    /// Buttons for the selected block, under it.
    fn tools(&mut self, ctx: &egui::Context, id: BlockId, rect: Rect, clear: Rect) {
        const HEIGHT: f32 = 42.0;
        const WITH_ZOOM: f32 = 560.0;
        let Some(block) = self.session.block(id) else {
            return;
        };
        let power = match block.bypassed {
            _ if block.is_split() => split_switch(block.bypassed),
            true => "Switch on",
            false => "Bypass",
        };
        let tools: &[_] = if block.is_split() {
            let (icon, label) = if self.session.is_spread(id) {
                (Icon::Gather, "Pan lanes to the middle")
            } else {
                (Icon::Spread, "Pan lanes left and right")
            };
            &[
                (Icon::Power, power, Command::Bypass),
                (icon, label, Command::Spread),
                (Icon::SwapLanes, "Swap lanes", Command::Swap),
                (Icon::Parallel, "Add in parallel", Command::Parallel),
                (Icon::Copy, "Duplicate", Command::Duplicate),
                (Icon::Bin, "Remove split, keep pedals", Command::Remove),
            ]
        } else {
            &[
                (Icon::Power, power, Command::Bypass),
                (Icon::Swap, "Swap", Command::Swap),
                (Icon::Parallel, "Add in parallel", Command::Parallel),
                (Icon::Split, "Split here", Command::Split),
                (Icon::Copy, "Duplicate", Command::Duplicate),
                (Icon::Bin, "Remove", Command::Remove),
            ]
        };
        let middle = rect.center().x;
        let tag = self.tag_room(block);
        let below = rect.bottom() + GAP + 7.0 + tag;
        let lowest = clear.bottom() - HEIGHT - GAP;
        let above = rect.top() - HEIGHT - GAP - 7.0;
        let top = if below > lowest && above >= clear.top() {
            above
        } else {
            below.min(lowest)
        };
        let refusal = |command| {
            let possible = match command {
                Command::Parallel => self.session.check_parallel(id),
                Command::Split => self.session.check_insert(&SPLIT, block.lane),
                Command::Duplicate => self.session.check_duplicate(id),
                _ => Ok(()),
            };
            possible.err().map(|error| sentence(&error))
        };
        let mut command = None;
        let mut toggle_learn = false;
        let mut toggle_cc_mode = false;
        let mut clear_midi = false;
        let midi_binding = block.midi_bypass;
        let is_learning = self.midi.learning == Some(LearnTarget::BlockBypass(id));
        // From far away it would cover other gear, so it goes into the corner if there
        // is room next to the zoom buttons.
        let (position, pivot) = if self.stage.is_far() && clear.width() >= WITH_ZOOM {
            let corner = clear.left_bottom() + vec2(10.0, -6.0);
            (corner, Align2::LEFT_BOTTOM)
        } else {
            (pos2(middle, top), Align2::CENTER_TOP)
        };
        let area = Area::new(Id::unique("tools"))
            .fixed_pos(position)
            .pivot(pivot)
            .constrain_to(clear.shrink(6.0))
            .order(Order::Middle);
        area.show(ctx, |ui| {
            style::pill().inner_margin(Margin::same(4)).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    if !block.is_split() && stereo_switch(ui, block.stereo).clicked() {
                        command = Some(Command::Stereo);
                    }
                    for (icon, label, wanted) in tools {
                        let refusal = refusal(*wanted);
                        let button =
                            icon_button(ui, *icon, label, &keys::label(*wanted), refusal.is_none());
                        if button.clicked() {
                            command = Some(*wanted);
                        }
                        if let Some(reason) = refusal {
                            button.on_disabled_hover_ui(|ui| {
                                ui.label(*label);
                                ui.weak(reason);
                            });
                        }
                    }
                    if is_learning {
                        let btn = ui.add(
                            egui::Button::new(
                                RichText::new("MIDI\u{2026}")
                                    .font(style::strong(11.5))
                                    .color(style::ACCENT),
                            )
                            .min_size(vec2(48.0, 34.0)),
                        );
                        if btn
                            .on_hover_text("Waiting for MIDI — click to cancel")
                            .clicked()
                        {
                            toggle_learn = true;
                        }
                    } else if let Some(binding) = midi_binding {
                        let mode_hint = match binding {
                            MidiBinding::Cc {
                                mode: CcMode::Switch,
                                ..
                            } => "On/Off (0-63 / 64-127)",
                            MidiBinding::Cc {
                                mode: CcMode::Toggle,
                                ..
                            } => "Toggle",
                            _ => "Toggle",
                        };
                        let btn = ui.add(
                            egui::Button::new(
                                RichText::new(binding.short_label())
                                    .font(style::strong(11.5))
                                    .color(style::ACCENT),
                            )
                            .min_size(vec2(48.0, 34.0)),
                        );
                        let btn = btn.on_hover_ui(|ui| {
                            ui.label(format!("MIDI bypass: {binding}"));
                            ui.weak(format!(
                                "{mode_hint} \u{b7} Click to re-learn, right-click for options"
                            ));
                        });
                        if btn.clicked() {
                            toggle_learn = true;
                        }
                        btn.context_menu(|ui| {
                            if ui.button("Re-learn MIDI\u{2026}").clicked() {
                                toggle_learn = true;
                                ui.close();
                            }
                            if let MidiBinding::Cc { mode, .. } = binding {
                                let label = match mode {
                                    CcMode::Toggle => "Switch to On/Off mode (0-63 / 64-127)",
                                    CcMode::Switch => "Switch to Toggle mode (momentary)",
                                };
                                if ui.button(label).clicked() {
                                    toggle_cc_mode = true;
                                    ui.close();
                                }
                            }
                            if ui.button("Clear MIDI").clicked() {
                                clear_midi = true;
                                ui.close();
                            }
                        });
                    } else {
                        let btn = icon_button(ui, Icon::Midi, "MIDI learn bypass", "", true);
                        if btn.clicked() {
                            toggle_learn = true;
                        }
                    }
                });
            });
        });
        if toggle_learn {
            let target = LearnTarget::BlockBypass(id);
            self.midi.learning = if self.midi.learning == Some(target) {
                None
            } else {
                Some(target)
            };
            ctx.request_repaint();
        }
        if toggle_cc_mode && let Some(binding) = midi_binding {
            self.session.commit();
            self.session
                .set_midi_bypass(id, Some(binding.with_toggled_mode()));
            self.session.commit();
            ctx.request_repaint();
        }
        if clear_midi {
            self.session.commit();
            self.session.set_midi_bypass(id, None);
            self.session.commit();
            ctx.request_repaint();
        }
        if let Some(command) = command {
            self.run(ctx, command);
        }
    }

    /// The value of the control under the pointer, or else of the focused one.
    fn readout(&mut self, ui: &Ui, ctx: &egui::Context, clear: Rect) {
        let last = self.readout.take();
        let focused = self.focused_knob(ctx);
        let edited = (self.editing.as_ref()).map(|editing| (editing.id, editing.param));
        let hovered = self.stage.hovered_knob();
        let Some((id, param)) = edited.or(hovered).or(focused) else {
            return;
        };
        let Some((block, knob)) = (self.session.block(id)).zip(self.knob_rect(id, param)) else {
            self.editing = None;
            return;
        };
        let (Some(spec), Some(&value)) = (block.effect.params.get(param), block.values.get(param))
        else {
            self.editing = None;
            return;
        };
        // The dashboard shows values itself, so there this is only for notes.
        let in_dashboard = self.dashboard.block() == Some(id);
        let clear = if in_dashboard { ui.max_rect() } else { clear };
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
        // Choosing a note takes room, so that waits until the knob is let go
        // and makes way when the pointer goes elsewhere.
        let note = self.session.note(id, param);
        let near = last.map_or(knob, |last| last.union(knob)).expand(24.0);
        let pointer = ctx.input(|i| i.pointer.latest_pos());
        let attended = self.by_keyboard || pointer.is_some_and(|at| near.contains(at));
        let in_section = in_dashboard && notes::of_tempo(block.effect).contains(&param);
        let can_pick = notes::can_follow(spec)
            && !in_section
            && clickable
            && attended
            && self.editing.is_none()
            && !self.is_holding();
        if in_dashboard && !can_pick {
            return;
        }
        let fits = |height| knob.top() - GAP - height >= clear.top();
        let gear = self.stage.block_rect(id).unwrap_or(knob);
        let (position, pivot) = if in_dashboard {
            // Above all of its knobs, not only this one.
            let edge = self.dashboard.rect().top() - 6.0;
            (pos2(knob.center().x, edge), Align2::CENTER_BOTTOM)
        } else if fits(if can_pick {
            note_panel::HEIGHT + 70.0
        } else {
            48.0
        }) {
            (knob.center_top() - vec2(0.0, GAP), Align2::CENTER_BOTTOM)
        } else if !can_pick {
            (knob.center_bottom() + vec2(0.0, GAP), Align2::CENTER_TOP)
        } else if gear.right() + note_panel::WIDTH + 40.0 < clear.right() {
            // Beside the gear, to leave its other controls free.
            (pos2(gear.right() + GAP + 7.0, knob.top()), Align2::LEFT_TOP)
        } else {
            (pos2(gear.left() - GAP - 7.0, knob.top()), Align2::RIGHT_TOP)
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
        let mut pick = None;
        let shown = area.show(ctx, |ui| {
            let frame = style::pill().inner_margin(Margin::symmetric(12, 7));
            frame.show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.set_width(match (can_pick, note) {
                        (true, _) => note_panel::WIDTH,
                        (false, Some((_, synced))) if synced.octaves != 0 => 180.0,
                        (false, Some(_)) => 120.0,
                        (false, None) => 84.0,
                    });
                    ui.spacing_mut().item_spacing.y = 1.0;
                    let name = RichText::new(spec.name).font(style::regular(11.0));
                    ui.label(name.color(style::MUTED));
                    if let Some(editing) = &mut self.editing {
                        finished = value_field(ui, spec, editing, 16.0);
                        return;
                    }
                    let text = match note {
                        Some((note, _)) => tempo::name(note),
                        None => value::format(spec, value),
                    };
                    let mut label = match note {
                        Some(_) => ui.label(RichText::new(text).font(style::strong(16.0))),
                        None => style::figures_label(ui, &text, style::strong(16.0)),
                    };
                    if let Some((note, synced)) = note
                        && let Some(sounding) = tempo::sounding(ui, spec, note, synced)
                    {
                        label |= sounding;
                    }
                    if clickable && !value::is_switch(spec) {
                        let label = label.interact(Sense::CLICK);
                        start = label.clicked();
                        label.on_hover_cursor(CursorIcon::Text);
                    }
                    if can_pick {
                        ui.add_space(5.0);
                        let light = self.tempo.light;
                        pick = note_panel::panel(ui, note.map(|(note, _)| note), light, false);
                    }
                });
            });
        });
        self.readout = clickable.then_some(shown.response.rect);
        if start {
            let note = note.map(|(note, _)| note);
            self.editing = Some(Editing::new(id, param, spec, value, note));
            ctx.request_repaint();
        }
        if let Some(pick) = pick {
            self.pick(ctx, id, param, pick);
            focus_on(ctx, knob_widget(id, param));
            ctx.request_repaint();
        }
        if let Some(entered) = finished {
            self.finish_typing(ctx, (id, param), entered);
        }
    }

    /// Takes what was typed, if anything.
    fn finish_typing(
        &mut self,
        ctx: &egui::Context,
        (id, param): (BlockId, usize),
        entered: Option<Entry>,
    ) {
        self.editing = None;
        if let Some(entry) = entered {
            self.enter(id, param, entry);
        }
        // Back to the control, to go on with the keyboard.
        focus_on(ctx, knob_widget(id, param));
        ctx.request_repaint();
    }

    /// Draws the dashboard, and what egui does better than the renderer: typing
    /// values, the name of a capture and a button to close it.
    pub(super) fn show_dashboard(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let id = self.dashboard.block();
        let edited = (self.editing.as_ref())
            .filter(|editing| Some(editing.id) == id)
            .map(|editing| editing.param);
        let session = &self.session;
        self.dashboard
            .paint(ui, edited, |param| Some(session.note(id?, param)?.0));
        let Some(block) = id.and_then(|id| self.session.block(id)).cloned() else {
            return;
        };
        for (param, spec) in block.effect.params.iter().enumerate() {
            let Some(window) = self.dashboard.value_rect(param) else {
                continue;
            };
            if edited == Some(param) {
                let size = self.dashboard.value_size();
                let mut field = ui.new_child(
                    egui::UiBuilder::new()
                        .max_rect(window.shrink2(vec2(3.0, 0.0)))
                        .layout(egui::Layout::centered_and_justified(
                            egui::Direction::LeftToRight,
                        )),
                );
                let editing = self.editing.as_mut();
                let entered =
                    editing.and_then(|editing| value_field(&mut field, spec, editing, size));
                if let Some(entered) = entered {
                    self.finish_typing(&ctx, (block.id, param), entered);
                }
                continue;
            }
            let widget = Id::unique(("value window", param));
            let response = ui.interact(window, widget, Sense::CLICK);
            let label = format!("Type {}", spec.name);
            response.widget_info(|| WidgetInfo::labeled(Role::Button, true, &label));
            let is_switch = value::is_switch(spec);
            if response.hovered() && !self.dashboard.held() {
                let ring = Stroke::new(1.0, style::ACCENT.gamma_multiply(0.6));
                ui.painter()
                    .rect_stroke(window, 4, ring, StrokeKind::Outside);
                ctx.set_cursor_icon(if is_switch {
                    CursorIcon::PointingHand
                } else {
                    CursorIcon::Text
                });
            }
            if response.clicked() {
                self.session.commit();
                self.by_keyboard = false;
                self.adjust(block.id, param, Command::Type);
                self.session.commit();
                if is_switch {
                    focus_on(&ctx, knob_widget(block.id, param));
                }
                ctx.request_repaint();
            }
        }
        self.tempo_section(ui, &block);
        if let Some(name) = self.dashboard.name_rect() {
            self.dashboard_tape(ui, name, &block);
        }
        let corner = self.dashboard.rect().right_top() + vec2(-40.0, 6.0);
        let close = Rect::from_min_size(corner, egui::Vec2::splat(34.0));
        let mut close = ui.new_child(egui::UiBuilder::new().max_rect(close));
        let keys = keys::label(Command::Deselect);
        if icon_button(&mut close, Icon::Close, "Close knobs", &keys, true).clicked() {
            self.deselect(&ctx);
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
            Some(Popup::Midi) => {
                if !self.midi_panel(ctx) {
                    self.popup = Some(Popup::Midi);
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
                    }
                    .into(),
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
            Some(Popup::Unkept(leave, reason)) => {
                let reason = sentence(&reason);
                let question = Question {
                    title: format!("Your edits to {} cannot be kept", self.document.name),
                    text: format!("{reason}. If you close now, you may lose the latest.").into(),
                    yes: "Try again",
                    no: Some("Close anyway"),
                };
                match question.ask(ctx) {
                    None => self.popup = Some(Popup::Unkept(leave, reason)),
                    Some(Answer::Yes) => self.leave_anyway(ctx, leave),
                    Some(Answer::No) => self.close_anyway(ctx, &leave),
                    Some(Answer::Cancel) => self.stay(),
                }
            }
            Some(Popup::Overwrite(replacing)) => {
                let question = Question {
                    title: format!("Replace {}?", replacing.file_name()),
                    text: "A different file with this name is already there.".into(),
                    yes: "Replace",
                    no: None,
                };
                match question.ask(ctx) {
                    None => self.popup = Some(Popup::Overwrite(replacing)),
                    Some(Answer::Yes) => self.overwrite(ctx, replacing),
                    Some(Answer::No | Answer::Cancel) => self.stay(),
                }
            }
            Some(Popup::RemoveModel(model, users)) => {
                let question = Question {
                    title: format!("Remove {}?", shorten(&model.name)),
                    text: used_by(&users).into(),
                    yes: "Remove anyway",
                    no: None,
                };
                match question.ask(ctx) {
                    None => self.popup = Some(Popup::RemoveModel(model, users)),
                    Some(Answer::Yes) => self.remove_model_anyway(model),
                    Some(Answer::No | Answer::Cancel) => {}
                }
            }
        }
    }

    /// Returns whether it was closed.
    fn help(&mut self, ctx: &egui::Context) -> bool {
        let modal = Modal::new(Id::unique("help")).frame(popup_frame(26));
        let response = modal.show(ctx, |ui| {
            let screen = ctx.content_rect().size();
            let count = if screen.x > 1100.0 { 3 } else { 2 };
            ui.set_width(340.0 * count as f32);
            let mut close = false;
            ui.horizontal(|ui| {
                ui.label(RichText::new("Keyboard shortcuts").font(style::strong(18.0)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    close = icon_button(ui, Icon::Close, "Close", "Esc", true).clicked();
                });
            });
            ui.add_space(10.0);
            let list = egui::ScrollArea::vertical().max_height(screen.y - 220.0);
            list.show(ui, |ui| {
                ui.columns(count, |columns| {
                    for (index, (heading, rows)) in HELP.iter().enumerate() {
                        shortcuts(&mut columns[index % count], heading, rows);
                    }
                });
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
        if self.popup.is_some() {
            return;
        }
        if let Some(part) = self.dashboard.hovered_part() {
            ctx.set_cursor_icon(match part {
                PartKind::Knob { .. } => CursorIcon::ResizeVertical,
                _ => CursorIcon::PointingHand,
            });
            return;
        }
        if !self.pointer.on_board() {
            return;
        }
        let Some(hover) = self.stage.hover() else {
            if self.stage.is_grabbed() {
                ctx.set_cursor_icon(CursorIcon::Grabbing);
            }
            return;
        };
        ctx.set_cursor_icon(match self.stage.part(hover) {
            Some(PartKind::Knob { .. }) => CursorIcon::ResizeVertical,
            Some(PartKind::Footswitch { .. } | PartKind::Toggle { .. }) => CursorIcon::PointingHand,
            _ if hover.active => CursorIcon::Grabbing,
            _ => CursorIcon::Grab,
        });
    }
}

/// The strip of the window beside a rectangle.
fn level(rect: Rect) -> Rect {
    Rect::everything_below(rect.top()).intersect(Rect::everything_above(rect.bottom()))
}

/// Shows and changes whether a block is mono or stereo.
fn stereo_switch(ui: &mut Ui, stereo: bool) -> egui::Response {
    const HALF: f32 = 52.0;
    const HEIGHT: f32 = 26.0;
    let (rect, response) = ui.allocate_exact_size(vec2(2.0 * HALF + 8.0, 34.0), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Switch, true, stereo, "Stereo"));
    let track = Rect::from_center_size(rect.center(), vec2(2.0 * HALF, HEIGHT));
    let moved = ui.animate_bool_with_time(response.id, stereo, 0.12);
    let thumb = Rect::from_min_size(track.min + vec2(HALF * moved, 0.0), vec2(HALF, HEIGHT));
    let painter = ui.painter();
    painter.rect_filled(track, 7, Color32::from_black_alpha(90));
    painter.rect_filled(thumb.shrink(2.0), 5, Color32::from_white_alpha(34));
    if response.hovered() || response.has_focus() {
        let ring = Stroke::new(1.0, Color32::from_white_alpha(50));
        painter.rect_stroke(track, 7, ring, StrokeKind::Inside);
    }
    for (index, text) in ["Mono", "Stereo"].into_iter().enumerate() {
        let x = track.left() + HALF * (index as f32 + 0.5);
        let is_on = stereo == (index == 1);
        let color = if is_on { style::TEXT } else { style::MUTED };
        let at = pos2(x, track.center().y);
        painter.text(at, Align2::CENTER_CENTER, text, style::strong(11.5), color);
    }
    let label = if stereo {
        "Play in mono"
    } else {
        "Play in stereo"
    };
    response.on_hover_ui(|ui| style::hint(ui, label, &keys::label(Command::Stereo)))
}

/// What switching a split does. Like an A/B box, it then plays only one lane.
fn split_switch(bypassed: bool) -> &'static str {
    if bypassed {
        "Play both lanes"
    } else {
        "Play lane A alone"
    }
}

/// What a screen reader says about a block.
fn spoken_place(chain: &[Block], block: &Block) -> String {
    let place = lanes::place(chain, block.id).unwrap_or_default();
    let count = lanes::children(chain, place.lane).count();
    let lane = match place.lane {
        Lane::Main => "",
        Lane::Branch(_, Side::A) => " in the upper lane",
        Lane::Branch(_, Side::B) => " in the lower lane",
    };
    format!(
        "{}, {} of {count}{lane}",
        block.effect.name,
        place.index + 1
    )
}

/// Edits a value. Returns the result once finished, which is `None` inside if
/// it was abandoned.
fn value_field(
    ui: &mut Ui,
    spec: &ParamSpec,
    editing: &mut Editing,
    size: f32,
) -> Option<Option<Entry>> {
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
        .font(style::strong(size))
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
    if editing.before.as_deref() == Some(editing.text.trim()) {
        // The text is rounded, the value is not.
        return Some(None);
    }
    match value::parse_entry(spec, &editing.text) {
        Some(entry) => Some(Some(entry)),
        None if enter => {
            editing.wrong = true;
            response.request_focus();
            None
        }
        None => Some(None),
    }
}

/// Follows the pointer while gear has not reached the board.
fn carried_picture(ctx: &egui::Context, gear: &Gear) {
    let Some(position) = ctx.input(|i| i.pointer.latest_pos()) else {
        return;
    };
    let layer = egui::LayerId::new(Order::Tooltip, Id::unique("carried"));
    let painter = ctx.layer_painter(layer);
    let rect = Rect::from_center_size(position, vec2(84.0, 110.0));
    super::pictures::paint(&painter, rect, gear);
}

/// Says which presets would lose an amp or cabinet.
fn used_by(presets: &[String]) -> String {
    let names: Vec<_> = presets.iter().take(3).map(|name| shorten(name)).collect();
    let more = match presets.len() - names.len() {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    let (play, they) = if presets.len() == 1 {
        ("plays", "It")
    } else {
        ("play", "They")
    };
    let names = names.join(", ");
    format!("{names}{more} {play} it. {they} will miss it until you choose another.")
}

struct Question {
    title: String,
    text: Cow<'static, str>,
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
            ui.label(RichText::new(&*self.text).color(style::MUTED));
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

fn shortcuts(ui: &mut Ui, heading: &str, rows: &[Shortcut]) {
    ui.label(RichText::new(heading).color(style::ACCENT));
    ui.add_space(2.0);
    for (keys, action) in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            let left = ui.cursor().left();
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    ui.add_space(3.0);
                }
                for cap in key.caps() {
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

pub(super) fn popup_frame(margin: i8) -> Frame {
    style::pill()
        .corner_radius(style::ROUND)
        .inner_margin(Margin::same(margin))
}
