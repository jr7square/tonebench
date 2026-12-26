//! The tuner: a floor unit that takes the place of the board while it is open.
//!
//! It listens to the instrument before any effect, on the interface's thread;
//! see [`tonebench_dsp::PitchDetector`].

mod display;
mod needle;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{
    self, Align2, Button, CursorIcon, EventFilter, Id, Key, Modifiers, Popup, Rect, Role, Sense,
    Stroke, Ui, WidgetInfo,
    accesskit::{Action, ActionData, Live, Toggled},
    layers::ShapeIdx,
    pos2, vec2,
};
use glam::{Vec2, Vec3};
use tonebench_dsp::PitchDetector;

use self::{
    display::{Glass, Message, StringState},
    needle::{Advice, Needle},
};
use super::{
    FIRST_STEP, LONGEST_STEP, Shell,
    audio::State,
    keys::{self, Command},
    sentence,
    settings::REFERENCES,
    stage,
    style::{self, Icon, icon_button},
    tuning::{NoteName, TUNINGS, Tuning, index_of},
};
use crate::{
    gear::tuner::{self as gear, DISPLAY_CENTER, REFERENCE, TUNING},
    scene::{Cable, Controls, Face, Item, PartKind, Pose, Scene},
};

/// Time between looks at the input while nothing is played.
const WAIT_SECONDS: f32 = 0.025;
/// Quieter than this for so long means that nothing is plugged in.
const NO_SIGNAL_LEVEL: f32 = -80.0;
const NO_SIGNAL_SECONDS: f64 = 2.5;
/// Louder than this for so long without a note deserves advice.
const UNCLEAR_LEVEL: f32 = -40.0;
const UNCLEAR_SECONDS: f64 = 0.8;
/// Height in millimetres from which the unit is set down.
const DROP: f32 = 36.0;
/// Time constant of the unit's own movements in seconds.
const MOVE_SECONDS: f32 = 0.045;
/// Pointer travel that turns a knob all the way, in points.
const TURN: f32 = 200.0;
/// Free space around the unit in millimetres.
const MARGIN: Vec2 = Vec2::new(34.0, 22.0);

/// An open tuner.
pub struct Tuner {
    /// Its sample rate and the detector, once audio is live.
    detector: Option<(f32, PitchDetector)>,
    samples: Vec<f32>,
    needle: Needle,
    /// The string the player has chosen, instead of the nearest.
    pinned: Option<usize>,
    /// Last time there was any sound, and last time it was a note or quiet.
    sound_at: f64,
    clear_at: f64,
    /// Whether sound comes from [`Shell::hear`] and not from live audio.
    simulated: bool,
    scene: Arc<Mutex<Scene>>,
    /// Height above the board as a share of [`DROP`].
    lift: f32,
    /// Brightness of the display.
    power: f32,
    controls: Controls,
    highlighted: Option<usize>,
    /// Travel of a knob while it is dragged, before it snaps.
    drag: Option<f32>,
    last_frame: Option<f64>,
}

/// What the display is about.
enum Status {
    Off,
    Connecting,
    Failed(String),
    NoSignal,
    Waiting,
    Unclear,
    Note,
}

impl Tuner {
    fn new(now: f64, strings: usize) -> Self {
        let mut needle = Needle::default();
        needle.reset(strings);
        Self {
            detector: None,
            samples: Vec::new(),
            needle,
            pinned: None,
            sound_at: now,
            clear_at: now,
            simulated: false,
            scene: Arc::default(),
            lift: 1.0,
            power: 0.0,
            controls: Controls::default(),
            highlighted: None,
            drag: None,
            last_frame: None,
        }
    }

    fn hear(&mut self, rate: f32, samples: &[f32], now: f64) {
        if self.detector.as_ref().is_none_or(|(old, _)| *old != rate) {
            self.detector = Some((rate, PitchDetector::new(rate)));
            (self.sound_at, self.clear_at) = (now, now);
        }
        if let Some((_, detector)) = &mut self.detector {
            detector.push(samples);
            if detector.level() > NO_SIGNAL_LEVEL {
                self.sound_at = now;
            }
            if detector.pitch().is_some() || detector.level() < UNCLEAR_LEVEL {
                self.clear_at = now;
            }
        }
    }

    fn status(&self, audio: &State, now: f64) -> Status {
        if self.detector.is_none() {
            return match audio {
                State::Off => Status::Off,
                State::Failed(reason) => Status::Failed(reason.clone()),
                State::Starting | State::Live => Status::Connecting,
            };
        }
        if self.needle.is_lit() {
            Status::Note
        } else if now - self.sound_at > NO_SIGNAL_SECONDS {
            Status::NoSignal
        } else if now - self.clear_at > UNCLEAR_SECONDS {
            Status::Unclear
        } else {
            Status::Waiting
        }
    }

    /// Moves the hardware. Returns whether it is still moving.
    fn step(&mut self, seconds: f32, target: &Controls, at_once: bool) -> bool {
        let share = if at_once {
            1.0
        } else {
            1.0 - (-seconds / MOVE_SECONDS).exp()
        };
        let mut moving = false;
        let mut follow = |value: &mut f32, target: f32| {
            *value += (target - *value) * share;
            if (*value - target).abs() < 0.002 {
                *value = target;
            } else {
                moving = true;
            }
        };
        follow(&mut self.lift, 0.0);
        if self.controls.knobs.len() != target.knobs.len() {
            self.controls = target.clone();
        }
        for (knob, target) in self.controls.knobs.iter_mut().zip(&target.knobs) {
            follow(knob, *target);
        }
        follow(&mut self.controls.pressed, target.pressed);
        follow(&mut self.controls.led, target.led);
        // The display comes on once the unit stands.
        if self.lift < 0.05 {
            follow(&mut self.power, 1.0);
        }
        moving
    }

    /// Arranges the picture of the unit with its display around `middle`,
    /// which is relative to the middle of the window.
    fn compose(&self, middle: egui::Vec2, scale: f32, pixels_per_point: f32) {
        let face = gear::face();
        let mut scene = self.scene.lock().unwrap_or_else(PoisonError::into_inner);
        scene.camera.center = -Vec2::new(middle.x, middle.y) / scale;
        scene.camera.pixels_per_mm = scale * pixels_per_point;
        scene.items.clear();
        scene.items.push(Item {
            face,
            pose: Pose {
                lift: self.lift * DROP,
                opacity: 1.0,
                ..Pose::default()
            },
            controls: self.controls.clone(),
            highlighted: self.highlighted,
            spread: [[0.0; 2]; 2],
        });
        if scene.cables.is_empty() {
            scene.cables = leads(face);
        }
    }
}

/// Cables from both edges of the window to the unit.
fn leads(face: &Face) -> Vec<Cable> {
    let jacks = face.parts.iter().filter_map(|part| match part.kind {
        PartKind::Jack { output } => Some((part.center, output)),
        _ => None,
    });
    jacks
        .map(|(jack, output)| {
            let side = if output { 1.0 } else { -1.0 };
            let points = (0..=60).map(|i| {
                let out = i as f32 * 8.0;
                // Straight out of the plug, then in a lazy bend.
                let bend = (out - 14.0).max(0.0);
                let sag = 26.0 * (1.0 - (-bend / 40.0).exp()) * (1.0 + 0.3 * (bend / 60.0).sin());
                Vec3::new(
                    jack.x + side * out,
                    jack.y + sag,
                    face.height / 2.0 * (-bend / 24.0).exp(),
                )
            });
            Cable {
                points: points.collect(),
                radius: 2.8,
                color: Vec3::new(0.012, 0.012, 0.014),
            }
        })
        .collect()
}

impl Shell {
    pub(super) fn toggle_tuner(&mut self, ctx: &egui::Context) {
        if self.tuner.take().is_none() {
            let now = ctx.input(|i| i.time);
            let mut tuner = Tuner::new(now, self.tuning().strings.len());
            // What was played before does not count.
            self.session.read_input(&mut tuner.samples);
            self.tuner = Some(tuner);
            self.editing = None;
        }
        ctx.request_repaint();
    }

    fn tuning(&self) -> &'static Tuning {
        &TUNINGS[index_of(&self.store.settings.tuner.tuning)]
    }

    /// Lets the tuner hear made-up sound, without live audio.
    pub fn hear(&mut self, rate: f32, samples: &[f32], now: f64) {
        if let Some(tuner) = &mut self.tuner {
            tuner.simulated = true;
            tuner.hear(rate, samples, now);
        }
    }

    /// Follows what is being played while the tuner is open.
    pub(super) fn listen(&mut self, ctx: &egui::Context, now: f64) {
        let tuning = self.tuning();
        let settings = &self.store.settings;
        let Some(tuner) = &mut self.tuner else {
            return;
        };
        tuner.samples.clear();
        self.session.read_input(&mut tuner.samples);
        if !tuner.simulated {
            let live = self.audio.state == State::Live;
            match self.audio.stats().filter(|_| live) {
                Some(stats) => {
                    let samples = std::mem::take(&mut tuner.samples);
                    tuner.hear(stats.format.sample_rate as f32, &samples, now);
                    tuner.samples = samples;
                }
                None => tuner.detector = None,
            }
        }
        let elapsed = (tuner.last_frame).map_or(FIRST_STEP, |last| (now - last).min(LONGEST_STEP));
        tuner.last_frame = Some(now);
        let elapsed = elapsed as f32;
        let pitch = (tuner.detector.as_ref()).and_then(|(_, detector)| detector.pitch());
        let reference = settings.tuner.reference;
        (tuner.needle).update(pitch, reference, tuning, tuner.pinned, elapsed);

        let index = index_of(&settings.tuner.tuning);
        let range = REFERENCES.end() - REFERENCES.start();
        let mute = f32::from(u8::from(settings.tuner.mute));
        let pressed = ctx.read_response(mute_widget());
        let pressed = pressed.is_some_and(|response| response.is_pointer_button_down_on());
        let target = Controls {
            knobs: vec![
                (reference - REFERENCES.start()) / range,
                index as f32 / (TUNINGS.len() - 1) as f32,
            ],
            pressed: f32::from(u8::from(pressed)),
            led: mute,
            tapped: 0.0,
        };
        let moving = tuner.step(elapsed, &target, settings.reduced_motion);
        if moving || tuner.needle.is_lit() {
            ctx.request_repaint();
        } else if tuner.detector.is_some() {
            ctx.request_repaint_after_secs(WAIT_SECONDS);
        }
    }

    /// Keys while the tuner is open.
    pub(super) fn tuner_keys(&mut self, ctx: &egui::Context) {
        if Popup::is_any_open(ctx) {
            return;
        }
        // Such as the tempo.
        let typing = ctx.text_edit_focused();
        let focused = ctx.memory(|memory| memory.focused());
        let events = ctx.input(|i| i.events.clone());
        for event in events {
            let egui::Event::Key {
                key,
                pressed: true,
                repeat,
                modifiers,
                ..
            } = event
            else {
                continue;
            };
            if self.tuner.is_none() {
                return;
            }
            let command = keys::command(key, modifiers).filter(|_| !repeat);
            if typing && !command.is_some_and(Command::is_global) {
                continue;
            }
            match command {
                Some(Command::Deselect) => self.toggle_tuner(ctx),
                Some(
                    command @ (Command::Tuner
                    | Command::Help
                    | Command::Audio
                    | Command::StepPreset(_)
                    | Command::Tap),
                ) => self.run(ctx, command),
                Some(command) if command.is_global() => self.run(ctx, command),
                _ => self.tuner_key(ctx, key, modifiers, focused),
            }
        }
    }

    fn tuner_key(
        &mut self,
        ctx: &egui::Context,
        key: Key,
        modifiers: Modifiers,
        focused: Option<Id>,
    ) {
        if modifiers.command || modifiers.ctrl || modifiers.alt {
            return;
        }
        let digit = |key: Key| key.name().parse::<usize>().ok();
        // Arrows move between other widgets.
        let free = focused.is_none();
        let pitch = focused == Some(knob_widget(REFERENCE));
        let tuning = focused == Some(knob_widget(TUNING));
        match key {
            Key::M => self.set_tuner_mute(!self.store.settings.tuner.mute),
            Key::R => self.set_reference(440.0),
            Key::ArrowUp if free || pitch => self.turn(REFERENCE, 1.0, modifiers.shift),
            Key::ArrowDown if free || pitch => self.turn(REFERENCE, -1.0, modifiers.shift),
            Key::ArrowRight if pitch => self.turn(REFERENCE, 1.0, modifiers.shift),
            Key::ArrowLeft if pitch => self.turn(REFERENCE, -1.0, modifiers.shift),
            Key::ArrowRight if free || tuning => self.turn(TUNING, 1.0, false),
            Key::ArrowLeft if free || tuning => self.turn(TUNING, -1.0, false),
            Key::ArrowUp if tuning => self.turn(TUNING, 1.0, false),
            Key::ArrowDown if tuning => self.turn(TUNING, -1.0, false),
            _ => {
                // Guitarists count from the thinnest string.
                if let Some(number) = digit(key) {
                    let count = self.tuning().strings.len();
                    self.pin(count.checked_sub(number).filter(|index| *index < count));
                }
            }
        }
        ctx.request_repaint();
    }

    /// Chooses a string, or none. Choosing it again lets it go.
    fn pin(&mut self, string: Option<usize>) {
        if let Some(tuner) = &mut self.tuner {
            tuner.pinned = string.filter(|_| tuner.pinned != string);
        }
    }

    fn set_tuner_mute(&mut self, mute: bool) {
        self.store.settings.tuner.mute = mute;
        self.store.save();
    }

    fn set_reference(&mut self, reference: f32) {
        // A float cannot be stepped exactly.
        let reference = (reference * 10.0).round() / 10.0;
        let reference = reference.clamp(*REFERENCES.start(), *REFERENCES.end());
        if self.store.settings.tuner.reference != reference {
            self.store.settings.tuner.reference = reference;
            self.start_over();
        }
    }

    fn set_tuning(&mut self, index: usize) {
        let id = TUNINGS[index.min(TUNINGS.len() - 1)].id;
        if self.store.settings.tuner.tuning != id {
            id.clone_into(&mut self.store.settings.tuner.tuning);
            self.start_over();
        }
    }

    /// Forgets which strings are in tune, because they no longer are.
    fn start_over(&mut self) {
        self.store.save();
        let strings = self.tuning().strings.len();
        if let Some(tuner) = &mut self.tuner {
            tuner.needle.reset(strings);
            tuner.pinned = None;
        }
    }

    /// Turns a knob by one step up or down.
    fn turn(&mut self, knob: usize, by: f32, fine: bool) {
        let settings = &self.store.settings.tuner;
        if knob == REFERENCE {
            let step = if fine { 0.1 } else { 1.0 };
            self.set_reference(settings.reference + by * step);
        } else {
            let index = index_of(&settings.tuning);
            self.set_tuning(index.saturating_add_signed(by as isize));
        }
    }

    /// Turns a knob to a travel from 0 to 1.
    fn turn_to(&mut self, knob: usize, travel: f32, fine: bool) {
        if knob == REFERENCE {
            let value = egui::lerp(REFERENCES, travel);
            let step = if fine { 10.0 } else { 2.0 };
            self.set_reference((value * step).round() / step);
        } else {
            self.set_tuning((travel * (TUNINGS.len() - 1) as f32).round() as usize);
        }
    }

    /// Draws the tuner and handles the pointer. `area` is the window and `clear`
    /// the part of it that is free.
    pub(super) fn show_tuner(&mut self, ui: &mut Ui, picture: ShapeIdx, area: Rect, clear: Rect) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        let Some(tuner) = &self.tuner else {
            return;
        };
        let face = gear::face();
        let room = face.size + 2.0 * MARGIN;
        let scale = (clear.width() / room.x).min(clear.height() / room.y);
        let pixels = ctx.pixels_per_point();
        tuner.compose(clear.center() - area.center(), scale, pixels);
        let size = [area.width(), area.height()].map(|side| (side * pixels).round() as u32);
        let shape = stage::paint(&ctx, stage::Surface::Board, area, &tuner.scene, size);
        ui.painter().set(picture, shape);
        let (status, power) = (tuner.status(&self.audio.state, now), tuner.power);

        let glass = Glass {
            center: clear.center() + vec2(DISPLAY_CENTER.x, DISPLAY_CENTER.y) * scale,
            scale,
        };
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(clear));
        if power > 0.0 {
            ui.scope(|ui| {
                ui.multiply_opacity(power);
                self.tuner_display(ui, glass, &status);
            });
        }
        self.tuner_controls(ui, clear.center(), scale);
        describe(ui, glass, &status, self.tuner.as_ref(), self.tuning());

        let corner = clear.right_top() + vec2(-46.0, 12.0);
        let close = Rect::from_min_size(corner, egui::Vec2::splat(34.0));
        ui.painter().rect_filled(close, 8, style::RAISED);
        let close = egui::UiBuilder::new().max_rect(close);
        let mut close = ui.new_child(close);
        if icon_button(&mut close, Icon::Close, "Close tuner", "Esc", true).clicked() {
            self.toggle_tuner(&ctx);
        }
    }

    fn tuner_display(&mut self, ui: &mut Ui, glass: Glass, status: &Status) {
        let tuning = self.tuning();
        let Some(tuner) = &self.tuner else {
            return;
        };
        let moving = !self.store.settings.reduced_motion;
        display::paint(ui.painter(), glass, &tuner.needle, tuning, moving);
        let strings = if tuning.strings.is_empty() {
            "Any note"
        } else {
            "Play a string"
        };
        let failed;
        let message = match status {
            Status::Note => None,
            Status::Waiting => Some((strings, "One at a time, and let it ring")),
            Status::Unclear => Some(("One string at a time", "Mute the others with your hand")),
            Status::NoSignal => Some((
                "No signal",
                "Check the cable, and the volume on your instrument",
            )),
            Status::Connecting => Some(("Connecting\u{2026}", "Waiting for the audio server")),
            Status::Off => Some((
                "No live audio",
                "Choose where your instrument is plugged in",
            )),
            Status::Failed(reason) => {
                failed = sentence(reason);
                Some(("Audio is off", failed.as_str()))
            }
        };
        if let Some((title, text)) = message {
            display::message(ui.painter(), glass, &Message { title, text }, 1.0);
        }
        display::reflection(ui.painter(), glass);

        let reference = format!("A = {:.1} Hz", self.store.settings.tuner.reference);
        display::caption(
            ui.painter(),
            glass,
            104.0,
            Align2::RIGHT_CENTER,
            &reference,
            false,
        );
        if self.store.settings.tuner.mute {
            display::caption(
                ui.painter(),
                glass,
                0.0,
                Align2::CENTER_CENTER,
                "Muted",
                false,
            );
        }
        self.tuning_menu(ui, glass, tuning);
        self.string_names(ui, glass, tuning);
        if matches!(status, Status::Off | Status::Failed(_)) {
            let button = glass.rect(0.0, 1.0, 60.0, 9.0);
            let text = egui::RichText::new("Choose input").font(glass.font(3.2));
            let text = text.color(egui::Color32::from_rgb(30, 20, 6));
            let button = ui.put(button, Button::new(text).fill(style::ACCENT));
            if button.clicked() {
                self.open_audio_panel(ui.ctx());
            }
        }
    }

    /// The name of the tuning, which opens a list of all.
    fn tuning_menu(&mut self, ui: &mut Ui, glass: Glass, tuning: &Tuning) {
        let font = glass.font(3.4);
        let galley = (ui.painter()).layout_no_wrap(tuning.name.to_owned(), font, style::TEXT);
        let width = galley.size().x / glass.scale + 14.0;
        let rect = glass.rect(-107.0 + width / 2.0, -41.0, width, 8.5);
        let response = ui.interact(rect, Id::unique("tuning menu"), Sense::click());
        let label = format!("Tuning, {}", tuning.name);
        response.widget_info(|| WidgetInfo::labeled(Role::ComboBox, true, &label));
        style::paint_button(ui, rect, &response);
        let at = pos2(
            rect.left() + 3.0 * glass.scale,
            rect.center().y - galley.size().y / 2.0,
        );
        ui.painter().galley(at, galley, style::TEXT);
        let tip = rect.right_center() + vec2(-4.5, 0.6) * glass.scale;
        let arm = vec2(1.4, 1.4) * glass.scale;
        let chevron = vec![tip - arm, tip, tip + vec2(arm.x, -arm.y)];
        let line = Stroke::new(0.5 * glass.scale, style::MUTED);
        ui.painter().line(chevron, line);
        let mut chosen = None;
        Popup::menu(&response).show(|ui| {
            ui.set_min_width(210.0);
            for (index, other) in TUNINGS.iter().enumerate() {
                let button = Button::selectable(other.id == tuning.id, other.name);
                let notes = egui::RichText::new(notes(other))
                    .color(style::MUTED)
                    .size(11.5);
                if ui.add(button.right_text(notes)).clicked() {
                    chosen = Some(index);
                }
            }
        });
        response.on_hover_ui(|ui| style::hint(ui, "Tuning", "\u{2190} \u{2192}"));
        if let Some(index) = chosen {
            self.set_tuning(index);
        }
    }

    fn string_names(&mut self, ui: &Ui, glass: Glass, tuning: &Tuning) {
        let Some(tuner) = &self.tuner else {
            return;
        };
        let count = tuning.strings.len();
        let heard = tuner.needle.heard.and_then(|heard| heard.string);
        let mut chosen = None;
        for (index, note) in tuning.strings.iter().enumerate() {
            let rect = glass.string(index, count);
            let id = Id::unique(("tuner string", index));
            let response = ui.interact(rect, id, Sense::click());
            let name = NoteName::new(i32::from(*note), tuning.flats);
            let number = count - index;
            let pinned = tuner.pinned == Some(index);
            let tuned = tuner.needle.tuned.get(index) == Some(&true);
            let state = StringState {
                lit: if heard == Some(index) {
                    tuner.needle.glow
                } else {
                    0.0
                },
                tuned,
                pinned,
                pointed: response.hovered() || response.has_focus(),
            };
            display::string(ui.painter(), glass, rect, (name, number), state);
            if response.has_focus() {
                let ring = Stroke::new(1.5, style::ACCENT);
                let corner = 3.0 * glass.scale;
                let rect = rect.expand(2.0);
                (ui.painter()).rect_stroke(rect, corner, ring, egui::StrokeKind::Outside);
            }
            let tuned = if tuned { ", in tune" } else { "" };
            let label = format!("String {number}, {}{tuned}", name.spoken());
            response.widget_info(|| WidgetInfo::selected(Role::Button, true, pinned, &label));
            let hint = if pinned {
                "Go back to the nearest string"
            } else {
                "Tune only this string"
            };
            let response = response.on_hover_ui(|ui| style::hint(ui, hint, &number.to_string()));
            if response.clicked() {
                chosen = Some(index);
            }
        }
        if chosen.is_some() {
            self.pin(chosen);
        }
    }

    /// Knobs and footswitch, which the board's renderer draws.
    fn tuner_controls(&mut self, ui: &Ui, center: egui::Pos2, scale: f32) {
        let mut highlighted = None;
        for (index, part) in gear::face().parts.iter().enumerate() {
            let at = center + vec2(part.center.x, part.center.y) * scale;
            let rect =
                |radius: f32| Rect::from_center_size(at, egui::Vec2::splat(2.0 * radius * scale));
            let response = match part.kind {
                PartKind::Knob { param, radius, .. } => self.tuner_knob(ui, param, rect(radius)),
                PartKind::Footswitch { radius } => self.mute_switch(ui, rect(radius * 1.35)),
                _ => continue,
            };
            if response.hovered() || response.has_focus() || response.dragged() {
                highlighted = Some(index);
            }
            if response.has_focus() {
                let ring = Stroke::new(2.0, style::ACCENT);
                let radius = response.rect.width() / 2.0 + 5.0;
                ui.painter().circle_stroke(at, radius, ring);
            }
        }
        if let Some(tuner) = &mut self.tuner
            && tuner.highlighted != highlighted
        {
            tuner.highlighted = highlighted;
            ui.ctx().request_repaint();
        }
    }

    fn mute_switch(&mut self, ui: &Ui, rect: Rect) -> egui::Response {
        let mute = self.store.settings.tuner.mute;
        let response = ui.interact(rect, mute_widget(), Sense::click());
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_role(Role::Switch);
            node.set_label("Mute while tuning");
            node.set_toggled(if mute { Toggled::True } else { Toggled::False });
            node.add_action(Action::Click);
        });
        let hint = if mute { "Hear yourself" } else { "Mute" };
        let response = (response.on_hover_cursor(CursorIcon::PointingHand))
            .on_hover_ui(|ui| style::hint(ui, hint, "M"));
        if response.clicked() {
            self.set_tuner_mute(!mute);
            ui.ctx().request_repaint();
        }
        response
    }

    fn tuner_knob(&mut self, ui: &Ui, knob: usize, rect: Rect) -> egui::Response {
        let ctx = ui.ctx();
        let id = knob_widget(knob);
        let response = ui.interact(rect, id, Sense::click_and_drag());
        let settings = &self.store.settings.tuner;
        let (reference, tuning) = (settings.reference, index_of(&settings.tuning));
        let is_pitch = knob == REFERENCE;
        ctx.accesskit_node_builder(id, |node| {
            node.set_role(Role::Slider);
            node.add_action(Action::Increment);
            node.add_action(Action::Decrement);
            if is_pitch {
                node.set_label("Reference pitch");
                node.set_value(format!("{reference:.1} Hz"));
                node.set_numeric_value(f64::from(reference));
                node.set_min_numeric_value(f64::from(*REFERENCES.start()));
                node.set_max_numeric_value(f64::from(*REFERENCES.end()));
                node.add_action(Action::SetValue);
            } else {
                node.set_label("Tuning");
                node.set_value(TUNINGS[tuning].name);
            }
        });
        let mut requests = Vec::new();
        ctx.input_mut(|i| {
            i.consume_accesskit_action_requests(id, |request| {
                let wanted = match (&request.action, &request.data) {
                    (Action::Increment, _) => (Some(1.0), None),
                    (Action::Decrement, _) => (Some(-1.0), None),
                    (Action::SetValue, Some(ActionData::NumericValue(value))) => {
                        (None, Some(*value as f32))
                    }
                    _ => return false,
                };
                requests.push(wanted);
                true
            });
        });
        for (step, value) in requests {
            if let Some(step) = step {
                self.turn(knob, step, false);
            }
            if let Some(value) = value.filter(|value| is_pitch && value.is_finite()) {
                self.set_reference(value);
            }
            ctx.request_repaint();
        }

        let (fine, scrolled) = ctx.input(|i| (i.modifiers.shift, i.smooth_scroll_delta().y));
        if response.drag_started()
            && let Some(tuner) = &mut self.tuner
        {
            tuner.drag = tuner.controls.knobs.get(knob).copied();
        }
        let mut moved = -response.drag_delta().y;
        if response.hovered() && !response.dragged() && scrolled != 0.0 {
            moved = scrolled * 0.5;
        }
        if moved != 0.0 {
            let speed = if fine { 0.2 } else { 1.0 };
            let travel = self.tuner.as_mut().map(|tuner| {
                let start = tuner.controls.knobs.get(knob).copied().unwrap_or_default();
                let travel = tuner.drag.unwrap_or(start) + moved * speed / TURN;
                let travel = travel.clamp(0.0, 1.0);
                tuner.drag = Some(travel);
                travel
            });
            if let Some(travel) = travel {
                self.turn_to(knob, travel, fine);
            }
            ctx.request_repaint();
        } else if !response.dragged()
            && response.hovered()
            && let Some(tuner) = &mut self.tuner
        {
            // The next turn starts from where the knob is.
            tuner.drag = None;
        }
        if response.double_clicked() && is_pitch {
            self.set_reference(440.0);
            ctx.request_repaint();
        }
        if response.has_focus() {
            let filter = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            ctx.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        }
        let (label, keys) = if is_pitch {
            ("Pitch of A. Double-click for 440 Hz", "\u{2191} \u{2193}")
        } else {
            ("Tuning", "\u{2190} \u{2192}")
        };
        (response.on_hover_cursor(CursorIcon::ResizeVertical))
            .on_hover_ui(|ui| style::hint(ui, label, keys))
    }
}

fn knob_widget(knob: usize) -> Id {
    Id::unique(("tuner knob", knob))
}

fn mute_widget() -> Id {
    Id::unique("tuner mute")
}

fn notes(tuning: &Tuning) -> String {
    let names = tuning.strings.iter();
    let names = names.map(|note| NoteName::new(i32::from(*note), tuning.flats).to_string());
    names.collect::<Vec<_>>().join(" ")
}

/// Tells a screen reader what the display shows.
fn describe(ui: &Ui, glass: Glass, status: &Status, tuner: Option<&Tuner>, tuning: &Tuning) {
    let heard = tuner.and_then(|tuner| {
        let needle = &tuner.needle;
        Some((needle.heard?, needle.advice()?, needle.cents))
    });
    // Spoken whenever it changes, so without numbers that always do.
    let (short, long) = match (status, heard) {
        (Status::Note, Some((heard, advice, cents))) => {
            let name = heard.name(tuning).spoken();
            let advice = match advice {
                Advice::Up => "tune up",
                Advice::InTune => "in tune",
                Advice::Down => "tune down",
            };
            let wanted = heard.wanted(tuning);
            let wanted = wanted.map_or(String::new(), |name| format!(" to {}", name.spoken()));
            let side = if cents < 0.0 { "flat" } else { "sharp" };
            (
                format!("{name}, {advice}{wanted}"),
                format!("{:.0} cents {side}", cents.abs()),
            )
        }
        (Status::NoSignal, _) => ("No signal".to_owned(), String::new()),
        (Status::Unclear, _) => ("One string at a time".to_owned(), String::new()),
        (Status::Off, _) => ("No live audio".to_owned(), String::new()),
        (Status::Connecting, _) => ("Connecting".to_owned(), String::new()),
        (Status::Failed(reason), _) => (format!("Audio is off. {reason}"), String::new()),
        (Status::Waiting | Status::Note, _) => ("Play a string".to_owned(), String::new()),
    };
    let status = ui.interact(
        glass.rect(0.0, -19.0, 120.0, 40.0),
        Id::unique("tuner status"),
        Sense::hover(),
    );
    status.widget_info(|| WidgetInfo::labeled(Role::Label, true, &short));
    ui.ctx().accesskit_node_builder(status.id, |node| {
        // A label's text is otherwise its value.
        node.set_label(short);
        node.set_live(Live::Polite);
    });
    let meter = ui.interact(
        glass.rect(0.0, 13.5, 202.0, 11.0),
        Id::unique("tuner meter"),
        Sense::hover(),
    );
    let label = "Distance from the note";
    meter.widget_info(|| WidgetInfo::labeled(Role::Meter, true, label));
    ui.ctx().accesskit_node_builder(meter.id, |node| {
        node.set_value(long);
        if let Some((_, _, cents)) = heard.filter(|(heard, ..)| heard.away == 0) {
            node.set_numeric_value(cents);
        }
        node.set_min_numeric_value(-50.0);
        node.set_max_numeric_value(50.0);
    });
}
