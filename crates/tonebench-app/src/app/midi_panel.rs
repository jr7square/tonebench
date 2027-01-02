//! MIDI settings, device selection, and MIDI Learn UI.

use eframe::egui::{
    self, Align, Align2, Area, Color32, Id, Layout, Margin, Modal, Order, Rect, RichText, Role,
    ScrollArea, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use tonebench_engine::{BlockId, CcMode, MidiBinding, MidiMessage, SNAPSHOT_COUNT};

use super::{
    Shell,
    document::Popup,
    midi::{ALL_PORTS, LearnTarget, MidiState},
    overlay::popup_frame,
    sentence,
    style::{self, Icon, icon_button, paint_button},
};

/// How long the MIDI activity light stays lit after a message arrives.
const FLASH_SECONDS: f64 = 0.25;

impl Shell {
    /// Connects standalone MIDI input to the saved port, if any.
    pub fn start_midi(&mut self, ctx: &egui::Context) {
        if self.hosted {
            return;
        }
        if let Some(port) = self.store.settings.midi.port.clone() {
            self.midi.connect(ctx, port);
        }
    }

    /// Opens the MIDI settings modal and refreshes standalone ports.
    pub(super) fn open_midi_panel(&mut self, ctx: &egui::Context) {
        self.popup = Some(Popup::Midi);
        if !self.hosted {
            self.midi.list(ctx);
        }
    }

    /// Whether a MIDI message arrived recently enough to flash the indicator.
    pub(super) fn midi_flashing(&self, ctx: &egui::Context, now: f64) -> bool {
        let Some((_, at)) = self.midi.last_message else {
            return false;
        };
        let remaining = at + FLASH_SECONDS - now;
        if remaining > 0.0 {
            ctx.request_repaint_after_secs(remaining as f32);
            true
        } else {
            false
        }
    }

    /// Floating banner shown while waiting for a MIDI message to learn.
    pub(super) fn midi_learn_banner(&mut self, ctx: &egui::Context, clear: Rect) {
        let Some(target) = self.midi.learning else {
            return;
        };
        let label = self.learn_target_name(target);
        let mut cancel = false;
        let area = Area::new(Id::unique("midi_learn_banner"))
            .fixed_pos(pos2(clear.center().x, clear.bottom() - 16.0))
            .pivot(Align2::CENTER_BOTTOM)
            .constrain_to(clear.shrink(8.0))
            .order(Order::Foreground);
        area.show(ctx, |ui| {
            style::pill()
                .stroke(Stroke::new(1.5, style::ACCENT))
                .inner_margin(Margin::symmetric(14, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Listening for MIDI for {label} \u{2014} press a footswitch or send a CC / Note"
                            ))
                            .color(style::ACCENT),
                        );
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
        });
        if cancel {
            self.midi.learning = None;
            ctx.request_repaint();
        }
    }

    pub(super) fn learn_target_name(&self, target: LearnTarget) -> String {
        match target {
            LearnTarget::BlockBypass(id) => self
                .session
                .block(id)
                .map_or_else(|| "pedal".to_owned(), |block| block.effect.name.to_owned()),
            LearnTarget::TapTempo => "Tap tempo".to_owned(),
            LearnTarget::Snapshot(slot) => {
                if let Some(scene) = self.session.scene(slot)
                    && !scene.name.is_empty()
                {
                    format!("Snapshot {} ({})", slot + 1, scene.name)
                } else {
                    format!("Snapshot {}", slot + 1)
                }
            }
            LearnTarget::PrevSnapshot => "Previous snapshot".to_owned(),
            LearnTarget::NextSnapshot => "Next snapshot".to_owned(),
            LearnTarget::PrevPreset => "Previous preset".to_owned(),
            LearnTarget::NextPreset => "Next preset".to_owned(),
        }
    }

    /// Shows the MIDI settings modal. Returns whether it was closed.
    pub(super) fn midi_panel(&mut self, ctx: &egui::Context) -> bool {
        if self.midi.learning.is_some()
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.midi.learning = None;
            ctx.request_repaint();
        }
        let now = ctx.input(|i| i.time);
        let flashing = self.midi_flashing(ctx, now);
        let mut close = false;
        let mut refresh = false;
        let mut connect_port: Option<Option<String>> = None;
        let mut learn_toggle: Option<LearnTarget> = None;
        let mut clear_global: Option<LearnTarget> = None;
        let mut block_mode_toggle: Option<BlockId> = None;
        let mut block_clear: Option<BlockId> = None;
        let mut save_settings = false;

        let modal = Modal::new(Id::unique("midi_panel")).frame(popup_frame(24));
        let response = modal.show(ctx, |ui| {
            ui.set_width(580.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("MIDI").font(style::strong(18.0)));
                ui.add_space(8.0);
                if let Some((message, _)) = self.midi.last_message {
                    let dot = if flashing { style::ACCENT } else { style::MUTED };
                    let (rect, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.5, dot);
                    ui.label(
                        RichText::new(format_message(message))
                            .font(style::regular(12.0))
                            .color(if flashing { style::TEXT } else { style::MUTED }),
                    );
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    close = icon_button(ui, Icon::Close, "Close", "Esc", true).clicked();
                });
            });
            ui.add_space(6.0);

            if self.hosted {
                ui.weak(
                    "Receiving MIDI from your DAW (VST3 / CLAP). Route a MIDI track or \
                     controller to this plugin.",
                );
            } else {
                self.midi_device_section(ui, &mut connect_port, &mut refresh);
            }

            ui.add_space(12.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Channel").font(style::strong(13.5)));
                ui.add_space(6.0);
                let current = self.store.settings.midi.channel;
                let selected_text = current.map_or_else(|| "All (Omni)".to_owned(), |c| format!("Channel {c}"));
                egui::ComboBox::from_id_salt("midi_channel")
                    .selected_text(selected_text)
                    .width(120.0)
                    .show_ui(ui, |ui| {
                        if ui
                            .selectable_value(&mut self.store.settings.midi.channel, None, "All (Omni)")
                            .changed()
                        {
                            save_settings = true;
                        }
                        for ch in 1..=16_u8 {
                            if ui
                                .selectable_value(
                                    &mut self.store.settings.midi.channel,
                                    Some(ch),
                                    format!("Channel {ch}"),
                                )
                                .changed()
                            {
                                save_settings = true;
                            }
                        }
                    });
                ui.add_space(16.0);
                if ui
                    .checkbox(
                        &mut self.store.settings.midi.program_changes_preset,
                        "Program Change loads presets",
                    )
                    .on_hover_text(
                        "Unmatched MIDI Program Change messages load presets from your set list \
                         (or library if the set list is empty).",
                    )
                    .changed()
                {
                    save_settings = true;
                }
            });

            ui.add_space(14.0);
            let max_height = (ctx.content_rect().height() - 330.0).clamp(180.0, 360.0);
            ScrollArea::vertical()
                .id_salt("midi_mappings")
                .max_height(max_height)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(RichText::new("Global controls").font(style::strong(13.5)));
                    ui.weak("Saved in Tonebench settings across all presets.");
                    ui.add_space(4.0);

                    let rows = [
                        (
                            "Tap tempo",
                            LearnTarget::TapTempo,
                            self.store.settings.midi.tap_tempo,
                        ),
                        (
                            "Snapshot 1",
                            LearnTarget::Snapshot(0),
                            self.store.settings.midi.snapshot_1,
                        ),
                        (
                            "Snapshot 2",
                            LearnTarget::Snapshot(1),
                            self.store.settings.midi.snapshot_2,
                        ),
                        (
                            "Snapshot 3",
                            LearnTarget::Snapshot(2),
                            self.store.settings.midi.snapshot_3,
                        ),
                        (
                            "Snapshot 4",
                            LearnTarget::Snapshot(3),
                            self.store.settings.midi.snapshot_4,
                        ),
                        (
                            "Previous snapshot",
                            LearnTarget::PrevSnapshot,
                            self.store.settings.midi.prev_snapshot,
                        ),
                        (
                            "Next snapshot",
                            LearnTarget::NextSnapshot,
                            self.store.settings.midi.next_snapshot,
                        ),
                        (
                            "Previous preset",
                            LearnTarget::PrevPreset,
                            self.store.settings.midi.prev_preset,
                        ),
                        (
                            "Next preset",
                            LearnTarget::NextPreset,
                            self.store.settings.midi.next_preset,
                        ),
                    ];
                    for (name, target, binding) in rows {
                        let learning = self.midi.learning == Some(target);
                        mapping_row(
                            ui,
                            name,
                            binding,
                            learning,
                            false,
                            || learn_toggle = Some(target),
                            || clear_global = Some(target),
                            || {},
                        );
                    }

                    ui.add_space(12.0);
                    ui.label(RichText::new("Pedals in this preset").font(style::strong(13.5)));
                    ui.weak("Saved with the preset. Toggle suits momentary switches; On/Off suits latching switches and DAW automation.");
                    ui.add_space(4.0);
                    let chain: Vec<_> = self
                        .session
                        .chain()
                        .iter()
                        .map(|block| (block.id, block.effect.name, block.midi_bypass))
                        .collect();
                    if chain.is_empty() {
                        ui.weak("No pedals on the board yet.");
                    } else {
                        for (index, (id, name, binding)) in chain.into_iter().enumerate() {
                            let target = LearnTarget::BlockBypass(id);
                            let learning = self.midi.learning == Some(target);
                            let label = format!("{}. {name}", index + 1);
                            mapping_row(
                                ui,
                                &label,
                                binding,
                                learning,
                                true,
                                || learn_toggle = Some(target),
                                || block_clear = Some(id),
                                || block_mode_toggle = Some(id),
                            );
                        }
                    }
                });
        });

        let closing = response.should_close();

        if let Some(choice) = connect_port {
            self.store.settings.midi.port = choice.clone();
            self.store.save();
            match choice {
                Some(port) => self.midi.connect(ctx, port),
                None => self.midi.disconnect(ctx),
            }
        }
        if refresh {
            self.midi.list(ctx);
        }
        if save_settings {
            self.store.save();
        }
        if let Some(target) = learn_toggle {
            if self.midi.learning == Some(target) {
                self.midi.learning = None;
            } else {
                self.midi.learning = Some(target);
            }
            ctx.request_repaint();
        }
        if let Some(target) = clear_global {
            self.set_global_midi_binding(target, None);
        }
        if let Some(id) = block_clear {
            self.session.commit();
            self.session.set_midi_bypass(id, None);
            self.session.commit();
        }
        if let Some(id) = block_mode_toggle
            && let Some(binding) = self.session.block(id).and_then(|block| block.midi_bypass)
        {
            self.session.commit();
            self.session
                .set_midi_bypass(id, Some(binding.with_toggled_mode()));
            self.session.commit();
        }

        if close || closing {
            // Leaving the modal does not cancel per-pedal learn started from the board,
            // only learn started for global settings if user explicitly closed it.
            if matches!(
                self.midi.learning,
                Some(
                    LearnTarget::TapTempo
                        | LearnTarget::Snapshot(_)
                        | LearnTarget::PrevSnapshot
                        | LearnTarget::NextSnapshot
                        | LearnTarget::PrevPreset
                        | LearnTarget::NextPreset
                )
            ) {
                self.midi.learning = None;
            }
            true
        } else {
            false
        }
    }

    fn midi_device_section(
        &self,
        ui: &mut Ui,
        connect_port: &mut Option<Option<String>>,
        refresh: &mut bool,
    ) {
        match &self.midi.state {
            MidiState::Off => ui.weak("No MIDI input connected."),
            MidiState::Connected(name) => {
                ui.colored_label(style::GOOD, format!("Connected: {name}"))
            }
            MidiState::Failed(reason) => ui.colored_label(style::DANGER, reason),
        };
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Input device").font(style::strong(13.5)));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Look again").clicked() {
                    *refresh = true;
                }
            });
        });
        let frame = egui::Frame::new()
            .fill(Color32::from_rgb(14, 14, 15))
            .corner_radius(8)
            .inner_margin(6);
        frame.show(ui, |ui| {
            ScrollArea::vertical()
                .id_salt("midi_ports")
                .max_height(110.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let chosen = self.store.settings.midi.port.as_deref();
                    if port_row(ui, "Off", chosen.is_none()) {
                        *connect_port = Some(None);
                    }
                    if port_row(ui, "All MIDI inputs", chosen == Some(ALL_PORTS)) {
                        *connect_port = Some(Some(ALL_PORTS.to_owned()));
                    }
                    match &self.midi.ports {
                        None => {
                            ui.weak("Looking for MIDI devices\u{2026}");
                        }
                        Some(Err(error)) => {
                            ui.colored_label(style::DANGER, sentence(error));
                        }
                        Some(Ok(ports)) => {
                            for port in ports {
                                let is_chosen = chosen == Some(port.name.as_str())
                                    || chosen == Some(port.id.as_str());
                                if port_row(ui, &port.name, is_chosen) {
                                    *connect_port = Some(Some(port.name.clone()));
                                }
                            }
                            if ports.is_empty() {
                                ui.weak("No hardware or virtual MIDI inputs found.");
                            }
                        }
                    }
                });
        });
    }

    pub(super) fn set_global_midi_binding(
        &mut self,
        target: LearnTarget,
        binding: Option<MidiBinding>,
    ) {
        let midi = &mut self.store.settings.midi;
        match target {
            LearnTarget::TapTempo => midi.tap_tempo = binding,
            LearnTarget::Snapshot(slot) if slot < SNAPSHOT_COUNT => {
                if let Some(entry) = midi.snapshot_mut(slot) {
                    *entry = binding;
                }
            }
            LearnTarget::PrevSnapshot => midi.prev_snapshot = binding,
            LearnTarget::NextSnapshot => midi.next_snapshot = binding,
            LearnTarget::PrevPreset => midi.prev_preset = binding,
            LearnTarget::NextPreset => midi.next_preset = binding,
            LearnTarget::BlockBypass(_) | LearnTarget::Snapshot(_) => return,
        }
        self.store.save();
    }
}

#[allow(clippy::too_many_arguments)]
fn mapping_row(
    ui: &mut Ui,
    name: &str,
    binding: Option<MidiBinding>,
    learning: bool,
    show_cc_mode: bool,
    mut on_learn: impl FnMut(),
    mut on_clear: impl FnMut(),
    mut on_toggle_mode: impl FnMut(),
) {
    let frame = egui::Frame::new()
        .fill(Color32::from_rgb(20, 20, 22))
        .corner_radius(7)
        .inner_margin(Margin::symmetric(10, 5));
    frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(name).color(style::TEXT));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if binding.is_some() && ui.button("Clear").clicked() {
                    on_clear();
                }
                let learn_text = if learning {
                    RichText::new("Listening\u{2026}").color(style::ACCENT)
                } else {
                    RichText::new("Learn")
                };
                if ui.button(learn_text).clicked() {
                    on_learn();
                }
                if show_cc_mode && let Some(MidiBinding::Cc { mode, .. }) = binding {
                    let mode_label = match mode {
                        CcMode::Toggle => "Toggle",
                        CcMode::Switch => "On/Off",
                    };
                    if ui
                        .button(RichText::new(mode_label).size(12.0).color(style::MUTED))
                        .on_hover_text(
                            "Click to switch between Toggle (momentary) and On/Off (0-63 / 64-127)",
                        )
                        .clicked()
                    {
                        on_toggle_mode();
                    }
                }
                if let Some(binding) = binding {
                    ui.label(
                        RichText::new(binding.label())
                            .font(style::strong(12.0))
                            .color(style::ACCENT),
                    );
                } else if !learning {
                    ui.weak("Unassigned");
                }
            });
        });
    });
}

fn port_row(ui: &mut Ui, label: &str, chosen: bool) -> bool {
    let size = vec2(ui.available_width(), 28.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::RadioButton, true, chosen, label));
    if chosen {
        ui.painter()
            .rect_filled(rect, 7, style::ACCENT.gamma_multiply(0.16));
    }
    paint_button(ui, rect, &response);
    let painter = ui.painter();
    let center = pos2(rect.left() + 14.0, rect.center().y);
    let (ring, color) = if chosen {
        painter.circle_filled(center, 3.0, style::ACCENT);
        (style::ACCENT, Color32::WHITE)
    } else {
        (Color32::from_white_alpha(90), style::TEXT)
    };
    painter.circle_stroke(center, 6.0, Stroke::new(1.5, ring));
    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        style::regular(13.0),
        color,
    );
    response.clicked()
}

fn format_message(message: MidiMessage) -> String {
    let ch = message.channel_number();
    match message {
        MidiMessage::ControlChange {
            controller, value, ..
        } => format!("Ch {ch} \u{b7} CC {controller} = {value}"),
        MidiMessage::NoteOn { note, velocity, .. } => {
            format!(
                "Ch {ch} \u{b7} Note {} ({note}) vel {velocity}",
                tonebench_engine::midi::note_name(note)
            )
        }
        MidiMessage::NoteOff { note, .. } => {
            format!(
                "Ch {ch} \u{b7} Note Off {}",
                tonebench_engine::midi::note_name(note)
            )
        }
        MidiMessage::ProgramChange { program, .. } => {
            format!("Ch {ch} \u{b7} PC {}", program + 1)
        }
    }
}
