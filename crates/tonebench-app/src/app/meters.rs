//! Input and output level: how they are watched and shown.

use std::{cell::Cell, ops::RangeInclusive};

use eframe::egui::{
    self, Align, Color32, CursorIcon, DragValue, EventFilter, Key, Layout, Modifiers, Rect,
    Response, RichText, Role, Sense, Shape, Stroke, Ui, Vec2, WidgetInfo, pos2, vec2,
};
use tonebench_dsp::{ParamSpec, Taper};
use tonebench_engine::{Level, Levels};

use super::{style, value};

/// Decibels shown.
const RANGE: RangeInclusive<f32> = -60.0..=0.0;
/// Where hard playing should peak at the input, for which the drives are made.
const TARGET: RangeInclusive<f32> = -14.0..=-6.0;
/// How fast the bar falls, in decibels per second.
const FALL: f32 = 26.0;
/// How long the highest peak stays marked, and clipping stays lit.
const HOLD: f64 = 1.5;
const CLIP_HOLD: f64 = 3.0;
/// How long a loud moment counts for the advice.
const MEMORY: f64 = 4.0;
/// Time between frames while there is sound, and while there is none.
const LIVELY: f32 = 1.0 / 40.0;
const QUIET: f32 = 0.2;

/// One side of the chain.
#[derive(Clone, Copy, Debug)]
pub struct Gauge {
    /// Falling peak in decibels.
    peak: f32,
    rms: f32,
    /// Highest recent peak, and when it was.
    top: (f32, f64),
    clipped_at: Option<f64>,
    /// Like `top`, but remembered for longer.
    loudest: (f32, f64),
}

impl Default for Gauge {
    fn default() -> Self {
        let silent = *RANGE.start();
        Self {
            peak: silent,
            rms: silent,
            top: (silent, 0.0),
            clipped_at: None,
            loudest: (silent, 0.0),
        }
    }
}

impl Gauge {
    fn update(&mut self, level: Level, now: f64, seconds: f32) {
        let silent = *RANGE.start();
        let decibels = |level: [f32; 2]| {
            let level = 20.0 * level[0].max(level[1]).log10();
            level.clamp(silent, *RANGE.end())
        };
        let peak = decibels(level.peak);
        // The average keeps its last value when audio stops, a peak does not.
        self.rms = if level.peak == [0.0; 2] {
            silent
        } else {
            decibels(level.rms)
        };
        self.peak = (self.peak - FALL * seconds).max(peak);
        for (mark, memory) in [(&mut self.top, HOLD), (&mut self.loudest, MEMORY)] {
            if peak >= mark.0 || now - mark.1 > memory {
                *mark = (peak, now);
            }
        }
        if level.clipped {
            self.clipped_at = Some(now);
        } else if self.clipped_at.is_some_and(|at| now - at > CLIP_HOLD) {
            self.clipped_at = None;
        }
    }

    fn is_lively(&self) -> bool {
        self.peak > *RANGE.start() || self.top.0 > *RANGE.start() || self.clipped_at.is_some()
    }
}

/// What to do about the input level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    /// Nothing is playing.
    Silent,
    /// Turn up.
    Raise,
    /// Leave it.
    Right,
    /// Turn down.
    Lower,
    /// The interface itself is overloaded; our gain cannot help.
    Overload,
}

impl Advice {
    /// Tells the player.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::Silent => "No signal. Play hard to set the input level.",
            Self::Raise => {
                "Too quiet. Play hard and turn this up until peaks reach the green zone."
            }
            Self::Right => "Just right. Hard playing peaks in the green zone.",
            Self::Lower => "Too loud. Turn this down until peaks stay in the green zone.",
            Self::Overload => "Your interface is clipping. Turn down the gain knob on it.",
        }
    }
}

/// Levels on their way from the engine to the screen.
#[derive(Default)]
pub struct Meters {
    /// Before the first pedal.
    pub input: Gauge,
    /// What is heard.
    pub output: Gauge,
    last: Option<f64>,
}

impl Meters {
    /// Takes in new levels. Returns the seconds until they should be looked at
    /// again.
    pub fn update(&mut self, levels: Levels, now: f64) -> f32 {
        let seconds = self.last.replace(now).map_or(0.0, |last| now - last);
        self.input.update(levels.input, now, seconds as f32);
        self.output.update(levels.output, now, seconds as f32);
        if self.input.is_lively() || self.output.is_lively() {
            LIVELY
        } else {
            QUIET
        }
    }

    /// What to do about the input level.
    #[must_use]
    pub fn advice(&self) -> Advice {
        if self.input.clipped_at.is_some() {
            return Advice::Overload;
        }
        match self.input.loudest.0 {
            peak if peak <= -50.0 => Advice::Silent,
            peak if peak < *TARGET.start() => Advice::Raise,
            peak if peak > *TARGET.end() => Advice::Lower,
            _ => Advice::Right,
        }
    }
}

/// One of the two level knobs.
pub struct Knob<'a> {
    /// What it sets, such as "Input".
    pub name: &'static str,
    /// In decibels.
    pub gain: &'a mut f32,
    /// Offered gains.
    pub range: RangeInclusive<f32>,
    /// Where a double click puts it.
    pub home: f32,
    /// Where its lit ring starts.
    pub lit_from: f32,
    /// Shown on hovering.
    pub hint: &'a str,
}

/// Size of a level knob with its name and value.
pub const KNOB_SIZE: Vec2 = vec2(46.0 + FIELD, 44.0);
/// Width of the name and the value.
const FIELD: f32 = 60.0;
/// Pointer travel from one end to the other.
const TRAVEL: f32 = 220.0;
/// Half of the angle a knob turns through, in radians.
const SWEEP: f32 = 2.36;
/// Turn per point the wheel scrolls, as a share of the whole.
const WHEEL_STEP: f32 = 0.001;

impl Knob<'_> {
    /// Shows the knob, its name and its value. Returns whether a change is
    /// complete and worth saving.
    pub fn show(mut self, ui: &mut Ui) -> bool {
        let layout = Layout::left_to_right(Align::Center);
        let spec = self.spec();
        let inner = ui.allocate_ui_with_layout(KNOB_SIZE, layout, |ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 1.0);
            let (rect, mut knob) =
                ui.allocate_exact_size(Vec2::splat(40.0), Sense::click_and_drag());
            self.turn(ui, &mut knob);
            knob.widget_info(|| {
                let name = format!("{} level", self.name);
                WidgetInfo::slider(true, f64::from(value::number(&spec, *self.gain)), name)
            });
            paint_knob(ui, rect, &self, &knob);
            let column = Layout::top_down(Align::Min);
            let field = ui.allocate_ui_with_layout(vec2(FIELD, 36.0), column, |ui| {
                ui.label(RichText::new(self.name).size(11.0).color(style::MUTED));
                ui.spacing_mut().button_padding = vec2(2.0, 0.0);
                ui.spacing_mut().interact_size = vec2(FIELD - 2.0, 19.0);
                field(ui, &spec, &mut *self.gain)
                    .on_hover_cursor(CursorIcon::ResizeHorizontal)
                    .on_hover_text("Click to type a level")
                    .accessible_name(format!("{} level in decibels", self.name))
            });
            let knob = knob
                .on_hover_cursor(CursorIcon::ResizeVertical)
                .on_hover_text(self.hint);
            is_done(&knob) || is_done(&field.inner)
        });
        inner.inner
    }

    /// The gain as a parameter, which is shown in decibels.
    fn spec(&self) -> ParamSpec {
        ParamSpec {
            id: value::APP_LEVEL,
            name: self.name,
            unit: "dB",
            min: *self.range.start(),
            max: *self.range.end(),
            default: self.home,
            taper: Taper::Linear,
        }
    }

    /// Follows the pointer, the wheel and the keyboard.
    fn turn(&mut self, ui: &Ui, knob: &mut Response) {
        let (low, high) = (*self.range.start(), *self.range.end());
        let mut by = 0.0;
        if knob.is_pointer_button_down_on() || knob.clicked() {
            knob.request_focus();
        }
        if knob.dragged() {
            // Up or to the right is louder.
            let fine = if ui.input(|i| i.modifiers.shift) {
                0.1
            } else {
                1.0
            };
            let moved = knob.drag_delta();
            by += (moved.x - moved.y) * fine * (high - low) / TRAVEL;
        }
        if knob.hovered() {
            by += (high - low)
                * WHEEL_STEP
                * ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta).y);
        }
        let mut steps = 0;
        if knob.has_focus() {
            let arrows = EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..EventFilter::default()
            };
            ui.memory_mut(|memory| memory.set_focus_lock_filter(knob.id, arrows));
            ui.input_mut(|i| {
                for (key, step) in [
                    (Key::ArrowUp, 1),
                    (Key::ArrowRight, 1),
                    (Key::ArrowDown, -1),
                    (Key::ArrowLeft, -1),
                ] {
                    steps += step * i.count_and_consume_key(Modifiers::NONE, key) as i32;
                }
            });
        }
        let fine = ui.input(|i| i.modifiers.shift);
        for _ in 0..steps.unsigned_abs() {
            *self.gain = value::step(&self.spec(), *self.gain, steps > 0, fine);
            knob.mark_changed();
        }
        let new = if knob.double_clicked() {
            self.home
        } else {
            (*self.gain + by).clamp(low, high)
        };
        if new != *self.gain {
            *self.gain = new;
            knob.mark_changed();
        }
    }
}

fn is_done(response: &Response) -> bool {
    response.drag_stopped() || response.changed() && !response.dragged()
}

/// The level as a number that can be dragged or typed.
fn field(ui: &mut Ui, spec: &ParamSpec, gain: &mut f32) -> Response {
    let before = *gain;
    let shown = value::format(spec, before);
    let mut number = f64::from(value::number(spec, before));
    let first = number;
    let typed = Cell::new(None);
    let widget = DragValue::new(&mut number)
        .range(spec.min..=spec.max)
        .speed(0.2)
        // The first digit alone could be much louder.
        .update_while_editing(false)
        .custom_formatter(|number, _| value::format(spec, value::from_number(spec, number as f32)))
        .custom_parser(|text| {
            // The text is rounded, the level is not.
            let gain = if text.trim() == shown {
                before
            } else {
                value::parse(spec, text)?
            };
            typed.set(Some(gain));
            Some(f64::from(value::number(spec, gain)))
        });
    let (mut response, is_typing) = ui
        .scope(|ui| {
            // Its own text would shake while the number changes.
            let is_typing = ui.memory(|memory| memory.has_focus(ui.next_auto_id()));
            if !is_typing {
                ui.visuals_mut().override_text_color = Some(Color32::TRANSPARENT);
            }
            (ui.add(widget), is_typing)
        })
        .inner;
    if let Some(typed) = typed.get() {
        *gain = typed;
    } else if number != first {
        *gain = value::from_number(spec, number as f32);
    }
    if *gain != before {
        // Even if it reads the same.
        response.mark_changed();
    }
    if !is_typing {
        let color = ui.style().interact(&response).text_color();
        let (at, text) = (response.rect.center(), value::format(spec, *gain));
        style::figures(ui.painter(), at, &text, &style::regular(13.5), color);
    }
    response
}

fn paint_knob(ui: &Ui, rect: Rect, knob: &Knob, response: &Response) {
    let painter = ui.painter();
    let center = rect.center();
    let angle = |gain: f32| {
        let (low, high) = (*knob.range.start(), *knob.range.end());
        SWEEP * (2.0 * (gain - low) / (high - low) - 1.0)
    };
    // Zero points up.
    let at = |angle: f32, radius: f32| center + radius * vec2(angle.sin(), -angle.cos());
    let arc = |from: f32, to: f32, color: Color32| {
        let points = (0..=24).map(|i| at(egui::lerp(from..=to, i as f32 / 24.0), 18.0));
        painter.add(Shape::line(points.collect(), Stroke::new(2.5, color)));
    };
    arc(-SWEEP, SWEEP, Color32::from_gray(52));
    let now = angle(*knob.gain);
    arc(angle(knob.lit_from), now, style::ACCENT);

    painter.circle_filled(
        center + vec2(0.0, 1.8),
        14.0,
        Color32::from_black_alpha(130),
    );
    painter.circle_filled(center, 14.0, Color32::from_gray(20));
    // Turned aluminium, lit from above.
    let lit = response.hovered() || response.dragged();
    for ring in 0..12 {
        let share = ring as f32 / 11.0;
        let shade = egui::lerp(86.0..=if lit { 176.0 } else { 154.0 }, share);
        let lift = vec2(0.0, -2.2 * share);
        painter.circle_filled(
            center + lift,
            13.0 - 6.0 * share,
            Color32::from_gray(shade as u8),
        );
    }
    let line = Stroke::new(2.4, Color32::from_gray(18));
    painter.line_segment([at(now, 5.0), at(now, 12.2)], line);
    if response.has_focus() {
        painter.circle_stroke(center, 20.5, Stroke::new(1.5, style::ACCENT));
    }
}

/// A meter for the level behind a knob.
pub fn show(ui: &mut Ui, name: &str, gauge: &Gauge, width: f32, is_input: bool) -> Response {
    let (rect, bar) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    bar.widget_info(|| {
        let text = format!("{name} meter, peak {:.0} dB", gauge.top.0);
        WidgetInfo::labeled(Role::Meter, true, text)
    });
    paint(ui, rect, gauge, is_input);
    bar
}

fn paint(ui: &Ui, rect: Rect, gauge: &Gauge, is_input: bool) {
    const LIGHT: f32 = 6.0;
    let painter = ui.painter();
    let bar = Rect::from_center_size(rect.center(), vec2(rect.width(), 8.0));
    let bar = bar.with_max_x(bar.right() - LIGHT - 4.0);
    let x = |level: f32| egui::remap_clamp(level, RANGE, bar.x_range());
    let to = |level: f32| bar.with_max_x(x(level));
    painter.rect_filled(bar, 3, Color32::from_rgb(9, 9, 10));
    if is_input {
        let zone = to(*TARGET.end()).with_min_x(x(*TARGET.start()));
        painter.rect_filled(zone, 2, style::GOOD.gamma_multiply(0.3));
    }
    let color = |level: f32| match level {
        level if level > -1.5 => style::DANGER,
        level if is_input && TARGET.contains(&level) => style::GOOD,
        level if is_input && level > *TARGET.end() => style::ACCENT,
        _ => Color32::from_rgb(188, 184, 174),
    };
    painter.rect_filled(to(gauge.peak), 3, color(gauge.peak).gamma_multiply(0.45));
    painter.rect_filled(to(gauge.rms), 3, color(gauge.peak));
    if gauge.top.0 > *RANGE.start() {
        let mark = Rect::from_center_size(pos2(x(gauge.top.0), bar.center().y), vec2(2.0, 8.0));
        painter.rect_filled(mark, 1, color(gauge.top.0));
    }
    let light = pos2(rect.right() - LIGHT / 2.0, rect.center().y);
    if gauge.clipped_at.is_some() {
        painter.circle_filled(light, LIGHT, style::DANGER.gamma_multiply(0.25));
        painter.circle_filled(light, LIGHT / 2.0, style::DANGER);
    } else {
        painter.circle_filled(light, LIGHT / 2.0, Color32::from_gray(44));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn levels(decibels: f32, clipped: bool) -> Levels {
        let level = Level {
            peak: [10.0_f32.powf(decibels / 20.0); 2],
            rms: [10.0_f32.powf(decibels / 20.0) * 0.3; 2],
            clipped,
        };
        Levels {
            input: level,
            output: level,
        }
    }

    #[test]
    fn guides_the_player_to_a_hot_pickup_level() {
        for (peak, clipped, advice) in [
            (-90.0, false, Advice::Silent),
            (-30.0, false, Advice::Raise),
            (-10.0, false, Advice::Right),
            (-2.0, false, Advice::Lower),
            (-10.0, true, Advice::Overload),
        ] {
            let mut meters = Meters::default();
            meters.update(levels(peak, clipped), 1.0);
            // Decided by the loudest moment, not by the pause after it.
            meters.update(levels(-55.0, false), 2.0);
            assert_eq!(meters.advice(), advice, "{peak}");
        }
    }

    #[test]
    fn shows_no_signal_once_audio_stops() {
        let mut meters = Meters::default();
        assert_eq!(meters.update(levels(-10.0, true), 1.0), LIVELY);
        let mut stopped = levels(-10.0, false);
        (stopped.input.peak, stopped.output.peak) = ([0.0; 2], [0.0; 2]);
        meters.update(stopped, 1.02);
        assert_eq!(meters.input.rms, *RANGE.start());
        let mut wait = LIVELY;
        for frame in 0..200 {
            wait = meters.update(stopped, 1.04 + f64::from(frame) * 0.025);
        }
        assert_eq!(wait, QUIET);
        assert_eq!(meters.advice(), Advice::Silent);
    }
}
