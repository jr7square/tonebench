//! The 4-snapshot selector floating at the top of the board.

use eframe::egui::{
    self, Align2, Area, Id, Key, Margin, Order, Rect, RichText, Role, Sense, Stroke, StrokeKind,
    TextEdit, Ui, WidgetInfo, pos2, vec2,
};
use tonebench_engine::SNAPSHOT_COUNT;

use super::{
    Shell,
    keys::{self, Command},
    midi::LearnTarget,
    style::{self, paint_button},
};

/// Longest snapshot display name, in characters.
const MAX_NAME: usize = 20;

/// State of an inline snapshot rename popup.
pub(super) struct RenamingSnapshot {
    pub slot: usize,
    pub text: String,
    pub opening: bool,
}

impl Shell {
    /// Shows the 4-snapshot bar at the top center of the board.
    pub(super) fn snapshot_bar(&mut self, ctx: &egui::Context, clear: Rect) {
        let active = self.session.active_scene();
        let has_any = self.session.has_scenes();
        let mut clicked_slot = None;
        let mut save_slot = None;
        let mut clear_slot = None;
        let mut copy_to = None;
        let mut start_rename = None;
        let mut learn_slot = None;
        let mut clear_midi_slot = None;

        let area = Area::new(Id::unique("snapshots"))
            .fixed_pos(pos2(clear.center().x, clear.top() + 8.0))
            .pivot(Align2::CENTER_TOP)
            .constrain_to(clear.shrink(6.0))
            .order(Order::Middle);

        area.show(ctx, |ui| {
            style::pill()
                .inner_margin(Margin::symmetric(5, 3))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 3.0;
                        ui.label(
                            RichText::new("Snapshots")
                                .font(style::regular(11.5))
                                .color(style::MUTED),
                        );
                        ui.add_space(3.0);
                        for slot in 0..SNAPSHOT_COUNT {
                            let scene = self.session.scene(slot);
                            let populated = scene.is_some();
                            let is_active =
                                active == slot && (populated || (!has_any && slot == 0));
                            let name = scene.map(|s| s.name.as_str()).unwrap_or("");
                            let midi = self.store.settings.midi.snapshot(slot);
                            let learning = self.midi.learning == Some(LearnTarget::Snapshot(slot));
                            let label = if name.is_empty() {
                                format!("{}", slot + 1)
                            } else {
                                format!("{}  {name}", slot + 1)
                            };
                            let response =
                                snapshot_button(ui, slot, &label, is_active, populated, learning);
                            let keys_label = keys::label(Command::Snapshot(slot));
                            let response = response.on_hover_ui(|ui| {
                                let title = if name.is_empty() {
                                    format!("Snapshot {}", slot + 1)
                                } else {
                                    format!("Snapshot {}: {name}", slot + 1)
                                };
                                style::hint(ui, &title, &keys_label);
                                if let Some(binding) = midi {
                                    ui.weak(format!("MIDI: {binding}"));
                                }
                                let sub = if populated {
                                    "Click to recall, right-click for options"
                                } else {
                                    "Empty — click to capture current board"
                                };
                                ui.weak(sub);
                            });
                            if response.clicked() {
                                clicked_slot = Some(slot);
                            }
                            response.context_menu(|ui| {
                                if ui.button("Capture current board here").clicked() {
                                    save_slot = Some(slot);
                                    ui.close();
                                }
                                if ui.button("Rename\u{2026}").clicked() {
                                    start_rename = Some((slot, name.to_owned()));
                                    ui.close();
                                }
                                if slot != active && ui.button("Copy from active").clicked() {
                                    copy_to = Some(slot);
                                    ui.close();
                                }
                                if populated && ui.button("Clear snapshot").clicked() {
                                    clear_slot = Some(slot);
                                    ui.close();
                                }
                                ui.separator();
                                let learn_label = if learning {
                                    "Cancel MIDI learn"
                                } else if let Some(binding) = midi {
                                    &format!("Re-learn MIDI ({})", binding.short_label())
                                } else {
                                    "MIDI learn\u{2026}"
                                };
                                if ui.button(learn_label).clicked() {
                                    learn_slot = Some(slot);
                                    ui.close();
                                }
                                if midi.is_some() && ui.button("Clear MIDI binding").clicked() {
                                    clear_midi_slot = Some(slot);
                                    ui.close();
                                }
                            });
                        }
                    });
                });
        });

        if let Some(slot) = clicked_slot {
            self.run(ctx, Command::Snapshot(slot));
        }
        if let Some(slot) = save_slot {
            self.finish_tapping();
            self.session.commit();
            self.session.save_scene(slot);
            self.session.commit();
            ctx.request_repaint();
        }
        if let Some(slot) = copy_to {
            self.finish_tapping();
            self.session.commit();
            self.session.copy_scene(active, slot);
            self.session.commit();
            ctx.request_repaint();
        }
        if let Some(slot) = clear_slot {
            self.finish_tapping();
            self.session.commit();
            self.session.clear_scene(slot);
            self.session.commit();
            ctx.request_repaint();
        }
        if let Some((slot, text)) = start_rename {
            self.renaming_snapshot = Some(RenamingSnapshot {
                slot,
                text,
                opening: true,
            });
            ctx.request_repaint();
        }
        if let Some(slot) = learn_slot {
            let target = LearnTarget::Snapshot(slot);
            if self.midi.learning == Some(target) {
                self.midi.learning = None;
            } else {
                self.midi.learning = Some(target);
            }
            ctx.request_repaint();
        }
        if let Some(slot) = clear_midi_slot {
            if let Some(binding) = self.store.settings.midi.snapshot_mut(slot) {
                *binding = None;
                self.store.save();
            }
            ctx.request_repaint();
        }

        self.show_snapshot_rename(ctx, clear);
    }

    fn show_snapshot_rename(&mut self, ctx: &egui::Context, clear: Rect) {
        let Some(mut renaming) = self.renaming_snapshot.take() else {
            return;
        };
        let mut commit = false;
        let mut cancel = false;
        let area = Area::new(Id::unique("snapshot_rename"))
            .fixed_pos(pos2(clear.center().x, clear.top() + 50.0))
            .pivot(Align2::CENTER_TOP)
            .constrain_to(clear.shrink(6.0))
            .order(Order::Foreground);
        area.show(ctx, |ui| {
            style::pill()
                .inner_margin(Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("Snapshot {}", renaming.slot + 1))
                                .font(style::strong(12.5)),
                        );
                        let edit = TextEdit::singleline(&mut renaming.text)
                            .desired_width(140.0)
                            .char_limit(MAX_NAME)
                            .hint_text("Name (e.g. Clean, Lead)");
                        let response = ui.add(edit);
                        if renaming.opening {
                            response.request_focus();
                            renaming.opening = false;
                        }
                        if response.lost_focus() {
                            if ui.input(|i| i.key_pressed(Key::Enter)) {
                                commit = true;
                            } else if ui.input(|i| i.key_pressed(Key::Escape)) {
                                cancel = true;
                            }
                        }
                        if style::primary_button(ui, "OK").clicked() {
                            commit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
        });
        if cancel {
            ctx.request_repaint();
        } else if commit {
            self.session.commit();
            self.session.rename_scene(renaming.slot, renaming.text);
            self.session.commit();
            ctx.request_repaint();
        } else {
            self.renaming_snapshot = Some(renaming);
        }
    }
}

fn snapshot_button(
    ui: &mut Ui,
    slot: usize,
    label: &str,
    active: bool,
    populated: bool,
    learning: bool,
) -> egui::Response {
    let font = if active {
        style::strong(12.5)
    } else {
        style::regular(12.5)
    };
    let color = if learning || active {
        style::ACCENT
    } else if populated {
        style::TEXT
    } else {
        style::MUTED
    };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, color);
    let width = (galley.size().x + 18.0).max(30.0);
    let (rect, response) = ui.allocate_exact_size(vec2(width, 26.0), Sense::click());
    response.widget_info(|| {
        WidgetInfo::selected(Role::Button, true, active, format!("Snapshot {}", slot + 1))
    });
    if learning {
        ui.painter()
            .rect_filled(rect, 7, style::ACCENT.gamma_multiply(0.24));
        ui.painter()
            .rect_stroke(rect, 7, Stroke::new(1.5, style::ACCENT), StrokeKind::Inside);
    } else if active {
        ui.painter()
            .rect_filled(rect, 7, style::ACCENT.gamma_multiply(0.18));
        ui.painter().rect_stroke(
            rect,
            7,
            Stroke::new(1.0, style::ACCENT.gamma_multiply(0.75)),
            StrokeKind::Inside,
        );
    } else {
        paint_button(ui, rect, &response);
        if populated {
            let dot = pos2(rect.center().x, rect.bottom() - 3.5);
            ui.painter()
                .circle_filled(dot, 1.5, style::MUTED.gamma_multiply(0.8));
        }
    }
    let text_pos = pos2(
        rect.center().x - galley.size().x / 2.0,
        rect.center().y - galley.size().y / 2.0 - if populated && !active { 1.0 } else { 0.0 },
    );
    ui.painter().galley(text_pos, galley, color);
    response
}
