//! The tuner: a pedal that takes the place of the board while it is open.
//!
//! It listens to the instrument before any effect, on the interface's thread;
//! see [`tonebench_dsp::PitchDetector`].

mod display;
mod needle;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::{
    self, Button, CursorIcon, Id, Key, Popup, Rect, Role, Sense, Stroke, Ui, WidgetInfo,
    accesskit::{Action, Live, Toggled},
    layers::ShapeIdx,
    vec2,
};
use glam::{Vec2, Vec3};
use tonebench_dsp::PitchDetector;

use self::{
    display::Glass,
    needle::{Advice, Needle},
};
use super::{
    FIRST_STEP, LONGEST_STEP, Shell,
    audio::State,
    keys::{self, Command},
    sentence, stage,
    style::{self, Icon, icon_button},
};
use crate::{
    gear::tuner::{self as gear, DISPLAY_CENTER},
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
/// Free space around the unit in millimetres.
const MARGIN: Vec2 = Vec2::new(30.0, 11.0);

/// An open tuner.
pub struct Tuner {
    /// Its sample rate and the detector, once audio is live.
    detector: Option<(f32, PitchDetector)>,
    samples: Vec<f32>,
    needle: Needle,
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
    fn new(now: f64) -> Self {
        Self {
            detector: None,
            samples: Vec::new(),
            needle: Needle::default(),
            sound_at: now,
            clear_at: now,
            simulated: false,
            scene: Arc::default(),
            lift: 1.0,
            power: 0.0,
            controls: Controls::default(),
            highlighted: None,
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
            let mut tuner = Tuner::new(now);
            // What was played before does not count.
            self.session.read_input(&mut tuner.samples);
            self.tuner = Some(tuner);
            self.editing = None;
        }
        ctx.request_repaint();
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
        let settings = &self.store.settings;
        let Some(tuner) = &mut self.tuner else {
            return;
        };
        tuner.samples.clear();
        self.session.read_input(&mut tuner.samples);
        if !tuner.simulated {
            let live = self.audio.state == State::Live;
            let stats = self.audio.stats().filter(|_| live);
            let rate = stats.map(|stats| stats.format.sample_rate as f32);
            match rate.or(self.hosted.then(|| self.session.sample_rate())) {
                Some(rate) => {
                    let samples = std::mem::take(&mut tuner.samples);
                    tuner.hear(rate, &samples, now);
                    tuner.samples = samples;
                }
                None => tuner.detector = None,
            }
        }
        let elapsed = (tuner.last_frame).map_or(FIRST_STEP, |last| (now - last).min(LONGEST_STEP));
        tuner.last_frame = Some(now);
        let elapsed = elapsed as f32;
        let pitch = (tuner.detector.as_ref()).and_then(|(_, detector)| detector.pitch());
        tuner.needle.update(pitch, elapsed);

        let mute = f32::from(u8::from(settings.tuner.mute));
        let pressed = ctx.read_response(mute_widget());
        let pressed = pressed.is_some_and(|response| response.is_pointer_button_down_on());
        let target = Controls {
            pressed: f32::from(u8::from(pressed)),
            led: mute,
            ..Controls::default()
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
                // On the board, this key does something else.
                _ if key == Key::M && modifiers.is_none() && !repeat => {
                    self.set_tuner_mute(!self.store.settings.tuner.mute);
                    ctx.request_repaint();
                }
                _ => {}
            }
        }
    }

    fn set_tuner_mute(&mut self, mute: bool) {
        self.store.settings.tuner.mute = mute;
        self.store.save();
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
        describe(ui, glass, &status, self.tuner.as_ref());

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
        let Some(tuner) = &self.tuner else {
            return;
        };
        display::paint(ui.painter(), glass, &tuner.needle);
        let failed = match status {
            Status::Failed(reason) => sentence(reason),
            _ => String::new(),
        };
        let message = match status {
            Status::Note => None,
            Status::Waiting => Some(("Play a string", "")),
            Status::Unclear => Some(("One string at a time", "")),
            Status::NoSignal => Some((
                "No signal",
                "Check the cable and your guitar\u{2019}s volume",
            )),
            Status::Connecting => Some(("Connecting\u{2026}", "")),
            Status::Off => Some(("No live audio", "")),
            Status::Failed(_) => Some(("Audio is off", failed.as_str())),
        };
        if let Some((title, text)) = message {
            let y = match status {
                Status::Failed(_) => -12.0,
                Status::Off | Status::NoSignal => -6.0,
                _ => 0.0,
            };
            display::message(ui.painter(), glass, y, title, text);
        }
        display::reflection(ui.painter(), glass);
        if matches!(status, Status::Off | Status::Failed(_)) {
            let y = if failed.is_empty() { 12.0 } else { 19.5 };
            let button = glass.rect(0.0, y, 50.0, 9.0);
            let text = egui::RichText::new("Choose your input").font(glass.font(3.0));
            let text = text.color(egui::Color32::from_rgb(30, 20, 6));
            let button = ui.put(button, Button::new(text).fill(style::ACCENT));
            if button.clicked() {
                self.open_audio_panel(ui.ctx());
            }
        }
    }

    /// The footswitch, which the board's renderer draws.
    fn tuner_controls(&mut self, ui: &Ui, center: egui::Pos2, scale: f32) {
        let parts = gear::face().parts.iter().enumerate();
        let mut switches = parts.filter_map(|(index, part)| match part.kind {
            PartKind::Footswitch { radius } => Some((index, part.center, radius)),
            _ => None,
        });
        let Some((index, at, radius)) = switches.next() else {
            return;
        };
        let at = center + vec2(at.x, at.y) * scale;
        let size = egui::Vec2::splat(2.0 * 1.35 * radius * scale);
        let response = self.mute_switch(ui, Rect::from_center_size(at, size));
        if response.has_focus() {
            let ring = Stroke::new(2.0, style::ACCENT);
            ui.painter().circle_stroke(at, size.x / 2.0 + 5.0, ring);
        }
        let highlighted = (response.hovered() || response.has_focus()).then_some(index);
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
}

fn mute_widget() -> Id {
    Id::unique("tuner mute")
}

/// Tells a screen reader what the display shows.
fn describe(ui: &Ui, glass: Glass, status: &Status, tuner: Option<&Tuner>) {
    let heard = tuner.and_then(|tuner| {
        let needle = &tuner.needle;
        Some((needle.note?, needle.advice()?, needle.cents))
    });
    // Spoken whenever it changes, so without numbers that always do.
    let short = match (status, heard) {
        (Status::Note, Some((note, advice, _))) => {
            let (letter, sharp) = needle::name(note);
            let sharp = if sharp { " sharp" } else { "" };
            let advice = match advice {
                Advice::Up => "too low, tune up",
                Advice::InTune => "in tune",
                Advice::Down => "too high, tune down",
            };
            format!("{letter}{sharp}, {advice}")
        }
        (Status::NoSignal, _) => "No signal".to_owned(),
        (Status::Unclear, _) => "One string at a time".to_owned(),
        (Status::Off, _) => "No live audio".to_owned(),
        (Status::Connecting, _) => "Connecting".to_owned(),
        (Status::Failed(reason), _) => format!("Audio is off. {reason}"),
        (Status::Waiting | Status::Note, _) => "Play a string".to_owned(),
    };
    let id = Id::unique("tuner status");
    let status = ui.interact(glass.whole(), id, Sense::hover());
    status.widget_info(|| WidgetInfo::labeled(Role::Label, true, &short));
    ui.ctx().accesskit_node_builder(status.id, |node| {
        // A label's text is otherwise its value.
        node.set_label(short);
        node.set_live(Live::Polite);
    });
    let id = Id::unique("tuner meter");
    let meter = ui.interact(glass.lamps(), id, Sense::hover());
    let label = "Distance from the note";
    meter.widget_info(|| WidgetInfo::labeled(Role::Meter, true, label));
    ui.ctx().accesskit_node_builder(meter.id, |node| {
        if let Some((_, _, cents)) = heard {
            let side = if cents < 0.0 { "flat" } else { "sharp" };
            node.set_value(format!("{:.0} cents {side}", cents.abs()));
            node.set_numeric_value(cents);
        }
        node.set_min_numeric_value(-50.0);
        node.set_max_numeric_value(50.0);
    });
}
