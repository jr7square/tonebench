//! The tempo: tapping it, showing it, and choosing note lengths.

use eframe::egui::{
    self, Color32, DragValue, Pos2, Rect, Response, RichText, Role, Sense, Stroke, Ui, WidgetInfo,
    pos2, vec2,
};
use tonebench_dsp::ParamSpec;
use tonebench_engine::BlockId;

use super::{
    Shell,
    keys::{self, Command},
    notes::{self, DIVISIONS, Feel, Note, Synced},
    session::TEMPOS,
    style, value,
};

/// Longest time between taps that belong together, just over a beat at the
/// slowest tempo.
const LONGEST_BEAT: f64 = 2.2;
/// Two taps closer than this are one tap that bounced.
const BOUNCE: f64 = 0.12;
/// A gap this many beats long means that the player stopped and began again.
const PAUSE_BEATS: f64 = 3.0;
/// Most beats averaged.
const BEATS: usize = 8;
/// How far a beat may be from the usual one to be counted.
const TOLERANCE: f64 = 0.18;
/// Beats without a tap after which tapping has ended.
const FINISHED_BEATS: f64 = 1.25;

/// Works out a tempo from taps.
#[derive(Debug, Default)]
pub struct Taps {
    last: Option<f64>,
    /// Seconds between taps, oldest first.
    beats: Vec<f64>,
}

impl Taps {
    /// Takes a tap at a time in seconds. Returns the tempo in beats per minute
    /// from the second tap on.
    pub fn tap(&mut self, now: f64) -> Option<f32> {
        let Some(last) = self.last else {
            self.last = Some(now);
            return None;
        };
        let gap = now - last;
        if (0.0..BOUNCE).contains(&gap) {
            return self.tempo();
        }
        self.last = Some(now);
        let paused = self.beat().is_some_and(|beat| gap > beat * PAUSE_BEATS);
        if !(0.0..=LONGEST_BEAT).contains(&gap) || paused {
            self.beats.clear();
            return None;
        }
        // Two beats that agree with each other but not with those before mean
        // that the player has changed the tempo.
        if let (Some(beat), Some(previous)) = (self.beat(), self.beats.last())
            && is_close(gap, *previous)
            && !is_close(gap, beat)
            && !is_close(*previous, beat)
        {
            self.beats.drain(..self.beats.len() - 1);
        }
        if self.beats.len() == BEATS {
            self.beats.remove(0);
        }
        self.beats.push(gap);
        self.tempo()
    }

    /// Length of the usual beat: the average of those near the median, so that
    /// a missed or extra tap does not count.
    fn beat(&self) -> Option<f64> {
        let mut sorted = self.beats.clone();
        sorted.sort_by(f64::total_cmp);
        // With two, the shorter: a missed tap is likelier than an extra one.
        let median = *sorted.get(sorted.len().checked_sub(1)? / 2)?;
        sorted.retain(|beat| is_close(*beat, median));
        Some(sorted.iter().sum::<f64>() / sorted.len() as f64)
    }

    /// Songs have whole tempos, and fingers are not more precise than that.
    fn tempo(&self) -> Option<f32> {
        let tempo = (60.0 / self.beat()?).round() as f32;
        Some(tempo.clamp(*TEMPOS.start(), *TEMPOS.end()))
    }
}

fn is_close(beat: f64, usual: f64) -> bool {
    (beat - usual).abs() <= usual * TOLERANCE
}

/// A tapped tempo that may still become more precise.
#[derive(Clone, Copy, Debug)]
struct Tapping {
    tempo: f32,
    /// What the session was given at the start. If it has something else now,
    /// the player has moved on.
    applied: f32,
    until: f64,
}

/// State of the tempo controls.
#[derive(Debug, Default)]
pub struct Tempo {
    taps: Taps,
    tapping: Option<Tapping>,
    /// Time of a beat, to which the light keeps.
    beat: f64,
    /// Until when the light shows a tempo that nothing follows.
    lively_until: f64,
}

impl Tempo {
    /// Whether a tapped tempo is not final yet.
    #[must_use]
    pub fn is_tapping(&self) -> bool {
        self.tapping.is_some()
    }
}

/// How long the light shows a tempo that nothing follows, after a change.
const LIVELY_SECONDS: f64 = 5.0;
/// Time in which the light fades to a third.
const FADE: f64 = 0.11;
/// After this it is dark.
const FLASH: f64 = 0.45;
/// Time between frames of the fading light, which is too small to need more.
const LIGHT_FRAME: f64 = 1.0 / 30.0;

/// Brightness of the light some seconds after a beat, and when to look again.
fn light(since_beat: f64, beat: f64) -> (f32, f64) {
    let since = since_beat.rem_euclid(beat);
    if since < FLASH {
        let left = (beat - since).min(LIGHT_FRAME);
        ((-since / FADE).exp() as f32, left)
    } else {
        (0.0, beat - since)
    }
}

impl Shell {
    /// Takes a tap. The second one already sets the tempo, so that it is heard
    /// at once. Later ones only make it more precise, which is applied after the
    /// last, because an echo that is retuned on every beat stumbles.
    pub(super) fn tap(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        self.tempo.beat = now;
        self.tempo.lively_until = now + LIVELY_SECONDS;
        if let Some(tempo) = self.tempo.taps.tap(now) {
            let until = now + 60.0 / f64::from(tempo) * FINISHED_BEATS;
            let applied = match self.tempo.tapping {
                Some(tapping) if tapping.applied == self.session.tempo() => tapping.applied,
                _ => {
                    self.session.commit();
                    self.session.set_tempo(tempo);
                    self.session.tempo()
                }
            };
            self.tempo.tapping = Some(Tapping {
                tempo,
                applied,
                until,
            });
        }
        ctx.request_repaint();
    }

    /// Settles for the tapped tempo and makes it one undo step.
    pub(super) fn finish_tapping(&mut self) {
        if let Some(tapping) = self.tempo.tapping.take()
            && tapping.applied == self.session.tempo()
        {
            self.session.set_tempo(tapping.tempo);
            self.session.commit();
        }
    }

    pub(super) fn poll_tapping(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(Tapping { until, .. }) = self.tempo.tapping {
            if now >= until {
                self.finish_tapping();
            } else {
                ctx.request_repaint_after_secs((until - now) as f32);
            }
        }
    }

    /// The tap button with its beat light, and the tempo.
    pub(super) fn tempo_controls(&mut self, ui: &mut Ui) {
        let shown = match self.tempo.tapping {
            Some(tapping) => tapping.tempo,
            None => self.session.tempo(),
        };
        let level = self.beat_light(ui.ctx(), shown);
        let button = tap_button(ui, level);
        // Reacting to the press, not the release, keeps time with the finger.
        let pressed = button.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
        let from_keyboard = button.clicked() && !ui.input(|i| i.pointer.any_click());
        if pressed || from_keyboard {
            self.tap(ui.ctx());
        }

        let mut tempo = shown;
        let field = DragValue::new(&mut tempo)
            .range(TEMPOS)
            .speed(0.4)
            .max_decimals(1)
            .custom_formatter(|tempo, _| format!("{} BPM", (tempo * 10.0).round() / 10.0))
            .custom_parser(|text| {
                let text = text.trim().to_lowercase().replace(',', ".");
                text.trim_end_matches("bpm").trim().parse().ok()
            })
            .update_while_editing(false);
        let response = ui.add(field.min_size(vec2(80.0, 30.0)));
        ui.ctx().accesskit_node_builder(response.id, |node| {
            node.set_label("Tempo");
        });
        if response.drag_started() {
            self.finish_tapping();
            self.session.commit();
        }
        if response.changed() && tempo != shown {
            let fine = ui.input(|i| i.modifiers.shift);
            if response.dragged() && !fine {
                tempo = tempo.round();
            }
            self.finish_tapping();
            self.session.set_tempo(tempo);
            self.tempo.lively_until = ui.input(|i| i.time) + LIVELY_SECONDS;
            if !response.dragged() {
                self.session.commit();
            }
        }
        if response.drag_stopped() {
            self.session.commit();
        }
        response.on_hover_ui(|ui| style::hint(ui, "Tempo", "Drag, or click to type"));
    }

    /// Brightness of the beat light. It rests when the tempo means nothing, so
    /// that an idle window stays idle.
    fn beat_light(&self, ctx: &egui::Context, tempo: f32) -> f32 {
        let now = ctx.input(|i| i.time);
        let alive = self.session.uses_tempo() || now < self.tempo.lively_until;
        if !alive || self.stage.reduced_motion() {
            return if alive { 0.6 } else { 0.0 };
        }
        let beat = 60.0 / f64::from(tempo);
        let (level, next) = light(now - self.tempo.beat, beat);
        ctx.request_repaint_after_secs(next as f32);
        level
    }

    /// Makes a parameter follow the tempo, or stop following it, in one step.
    pub(super) fn toggle_follow(&mut self, id: BlockId, param: usize) {
        let Some(block) = self.session.block(id) else {
            return;
        };
        let spec = &block.effect.params[param];
        if !notes::can_follow(spec) {
            return;
        }
        let note = match block.notes[param] {
            Some(_) => None,
            None => Some(notes::first_choice(
                block.effect,
                spec,
                block.values[param],
                self.session.tempo(),
            )),
        };
        self.choose_note(id, param, note);
    }

    pub(super) fn choose_note(&mut self, id: BlockId, param: usize, note: Option<Note>) {
        self.session.commit();
        self.session.set_note(id, param, note);
        self.session.commit();
    }
}

fn tap_button(ui: &mut Ui, level: f32) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(58.0, 34.0), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, "Tap tempo"));
    style::paint_button(ui, rect, &response);
    let painter = ui.painter();
    let lamp = pos2(rect.left() + 15.0, rect.center().y);
    let glow = style::ACCENT.gamma_multiply(level * 0.22);
    painter.circle_filled(lamp, 8.5, glow);
    painter.circle_filled(lamp, 6.0, glow);
    let dark = Color32::from_rgb(74, 50, 22);
    painter.circle_filled(lamp, 3.8, dark.lerp_to_gamma(style::ACCENT, level));
    let sparkle = Color32::from_white_alpha((60.0 + 150.0 * level) as u8);
    painter.circle_filled(lamp - vec2(1.0, 1.2), 1.1, sparkle);
    painter.text(
        pos2(rect.left() + 28.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        "Tap",
        style::regular(13.5),
        style::TEXT,
    );
    response.on_hover_ui(|ui| style::hint(ui, "Tap tempo", &keys::label(Command::Tap)))
}

/// What the player chose in [`note_picker`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pick {
    /// Follow the tempo at this note length.
    Note(Note),
    /// Start or stop following the tempo.
    Toggle,
}

/// Name of a note length for reading, such as `1/8 dotted`.
#[must_use]
pub fn name(note: Note) -> String {
    let feel = match note.feel {
        Feel::Straight => "",
        Feel::Dotted => " dotted",
        Feel::Triplet => " triplet",
    };
    format!("1/{}{feel}", note.division)
}

/// What a parameter that follows the tempo does, in full.
#[must_use]
pub fn describe(spec: &ParamSpec, note: Note, synced: Synced) -> String {
    let value = value::format(spec, synced.value);
    if synced.octaves == 0 {
        format!("{}, {value}", name(note))
    } else {
        let heard = name(notes::heard(note, synced.octaves));
        format!("{}, {value}, played as {heard}", name(note))
    }
}

/// Width of the readout while notes can be chosen in it.
pub const PICKER_WIDTH: f32 = 204.0;

/// Second line of the readout of a parameter that follows the tempo: what the
/// note comes to, and whether it had to be moved to fit.
pub fn sounding(ui: &mut Ui, spec: &ParamSpec, note: Note, synced: Synced) -> Response {
    let value = value::format(spec, synced.value);
    let text = if synced.octaves == 0 {
        RichText::new(value).color(style::MUTED)
    } else {
        let heard = notes::heard(note, synced.octaves);
        RichText::new(format!("Out of range, plays {heard}: {value}")).color(style::ACCENT)
    };
    ui.label(text.font(style::regular(11.5)))
}

/// Buttons for following the tempo.
pub fn note_picker(ui: &mut Ui, current: Option<Note>) -> Option<Pick> {
    let mut pick = None;
    ui.add_space(5.0);
    if follow_button(ui, current.is_some()).clicked() {
        pick = Some(Pick::Toggle);
    }
    let Some(current) = current else {
        return pick;
    };
    ui.add_space(5.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = ui.available_width() / DIVISIONS.len() as f32;
        for division in DIVISIONS {
            let note = Note {
                division,
                ..current
            };
            let plain = Note {
                feel: Feel::Straight,
                ..note
            };
            let paint = |painter: &egui::Painter, rect: Rect, color| {
                let head = pos2(rect.center().x - 1.0, rect.top() + 22.0);
                paint_note(painter, head, plain, color);
                painter.text(
                    pos2(rect.center().x, rect.bottom() - 3.0),
                    egui::Align2::CENTER_BOTTOM,
                    plain.to_string(),
                    style::regular(10.0),
                    color,
                );
            };
            let chosen = division == current.division;
            if choice(ui, vec2(width, 40.0), &name(plain), chosen, paint).clicked() {
                pick = Some(Pick::Note(note));
            }
        }
    });
    ui.add_space(2.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let width = ui.available_width() / Feel::ALL.len() as f32;
        for (feel, label) in Feel::ALL.into_iter().zip(["Straight", "Dotted", "Triplet"]) {
            let paint = |painter: &egui::Painter, rect: Rect, color| {
                let font = style::regular(12.0);
                painter.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    label,
                    font,
                    color,
                );
            };
            let chosen = feel == current.feel;
            if choice(ui, vec2(width, 26.0), label, chosen, paint).clicked() {
                pick = Some(Pick::Note(Note { feel, ..current }));
            }
        }
    });
    pick
}

fn follow_button(ui: &mut Ui, on: bool) -> Response {
    let label = if on {
        "Follows the tempo"
    } else {
        "Follow the tempo"
    };
    let size = vec2(ui.available_width(), 26.0);
    let paint = |painter: &egui::Painter, rect: Rect, color| {
        let galley = painter.layout_no_wrap(label.to_owned(), style::regular(12.0), color);
        let left = rect.center().x - (galley.size().x + 16.0) / 2.0;
        let quarter = Note {
            division: 4,
            feel: Feel::Straight,
        };
        paint_note(
            painter,
            pos2(left + 3.0, rect.center().y + 5.0),
            quarter,
            color,
        );
        let top = rect.center().y - galley.size().y / 2.0;
        painter.galley(pos2(left + 16.0, top), galley, color);
    };
    choice(ui, size, "Follow the tempo", on, paint)
        .on_hover_ui(|ui| style::hint(ui, "Follow the tempo", &keys::label(Command::Follow)))
}

/// One of several things to choose from.
fn choice(
    ui: &mut Ui,
    size: egui::Vec2,
    label: &str,
    chosen: bool,
    paint: impl FnOnce(&egui::Painter, Rect, Color32),
) -> Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, chosen, label));
    style::paint_button(ui, rect, &response);
    if chosen {
        let fill = style::ACCENT.gamma_multiply(0.16);
        ui.painter().rect_filled(rect.shrink(1.0), 6, fill);
    }
    let color = match (chosen, response.hovered()) {
        (true, _) => style::ACCENT,
        (false, true) => Color32::WHITE,
        (false, false) => style::MUTED,
    };
    paint(ui.painter(), rect, color);
    response
}

/// Draws a note without dots, with the middle of its head at `at`.
fn paint_note(painter: &egui::Painter, at: Pos2, note: Note, color: Color32) {
    const HEAD: egui::Vec2 = vec2(3.7, 2.7);
    const STEM: f32 = 14.0;
    let lean = egui::emath::Rot2::from_angle(-0.35);
    let head = (0..20).map(|i| {
        let angle = i as f32 / 20.0 * std::f32::consts::TAU;
        at + lean * (HEAD * egui::Vec2::angled(angle))
    });
    let hollow = note.division <= 2;
    let (fill, line) = if hollow {
        (Color32::TRANSPARENT, 1.4)
    } else {
        (color, 0.8)
    };
    let stroke = Stroke::new(line, color);
    painter.add(egui::Shape::convex_polygon(head.collect(), fill, stroke));
    if note.division == 1 {
        return;
    }
    let foot = at + vec2(HEAD.x - 0.3, -0.8);
    let top = foot - vec2(0.0, STEM);
    let stroke = Stroke::new(1.2, color);
    painter.line_segment([foot, top], stroke);
    let flags = note.division.ilog2().saturating_sub(2);
    for flag in 0..flags {
        let from = top + vec2(0.0, flag as f32 * 3.4);
        let points = [
            vec2(0.0, 0.0),
            vec2(1.2, 2.4),
            vec2(4.0, 4.2),
            vec2(4.2, 6.6),
        ];
        painter.line(points.map(|offset| from + offset).to_vec(), stroke);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Taps after each of these pauses and returns the last tempo.
    fn tapped(taps: &mut Taps, start: f64, gaps: &[f64]) -> Option<f32> {
        let mut now = start;
        let mut tempo = taps.tap(now);
        for gap in gaps {
            now += gap;
            tempo = taps.tap(now);
        }
        tempo
    }

    #[test]
    fn unsteady_taps_average_out() {
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 5.0, &[]), None);
        // 92 beats per minute, up to 25 ms off.
        let gaps = [0.667, 0.627, 0.662, 0.645, 0.675, 0.638];
        assert_eq!(tapped(&mut Taps::default(), 1.0, &gaps), Some(92.0));
        assert_eq!(tapped(&mut Taps::default(), 1.0, &[0.5]), Some(120.0));
    }

    #[test]
    fn missed_double_and_late_taps_do_not_count() {
        let steady = [0.5; 4];
        for odd in [&[1.0][..], &[0.05, 0.45], &[0.7], &[0.25, 0.25]] {
            let gaps = [&steady, odd, &[0.5, 0.5]].concat();
            let tempo = tapped(&mut Taps::default(), 0.0, &gaps);
            assert_eq!(tempo, Some(120.0), "{odd:?}");
        }
    }

    #[test]
    fn a_pause_starts_again() {
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 0.0, &[0.5, 0.5, 0.5]), Some(120.0));
        // Long after, and soon after but too long for a missed beat.
        assert_eq!(tapped(&mut taps, 60.0, &[]), None);
        assert_eq!(taps.tap(60.8), Some(75.0));
        assert_eq!(tapped(&mut taps, 60.8 + 2.1, &[]), Some(75.0));
        let mut taps = Taps::default();
        tapped(&mut taps, 0.0, &[0.4, 0.4]);
        assert_eq!(tapped(&mut taps, 2.1, &[]), None);
        assert_eq!(taps.tap(2.7), Some(100.0));
    }

    #[test]
    fn a_new_tempo_takes_over_without_a_pause() {
        let gaps = [0.5, 0.5, 0.5, 0.5, 0.5, 0.8, 0.8, 0.8];
        assert_eq!(tapped(&mut Taps::default(), 0.0, &gaps), Some(75.0));
    }

    #[test]
    fn extremes_stay_in_range() {
        assert_eq!(
            tapped(&mut Taps::default(), 0.0, &[0.13, 0.13]),
            Some(300.0)
        );
        assert_eq!(tapped(&mut Taps::default(), 0.0, &[2.1, 2.1]), Some(30.0));
        // A clock that jumps back does no harm.
        let mut taps = Taps::default();
        assert_eq!(tapped(&mut taps, 9.0, &[0.5, -3.0]), None);
        assert_eq!(taps.tap(7.0), Some(120.0));
    }

    #[test]
    fn the_light_flashes_on_the_beat_and_then_sleeps() {
        let (on, _) = light(4.0, 0.5);
        let (off, next) = light(4.46, 0.5);
        assert!(on > 0.99 && off == 0.0);
        assert!((next - 0.04).abs() < 1e-9);
        // A beat takes few frames.
        let mut now = 0.0;
        let frames = std::iter::from_fn(|| {
            now += light(now, 0.8).1;
            (now < 0.79).then_some(())
        });
        assert!(frames.count() < 16);
    }
}
