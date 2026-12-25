//! Input and output level: how they are watched and shown.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Color32, DragValue, Rect, RichText, Role, Sense, Ui, WidgetInfo, pos2, vec2,
};
use tonebench_engine::{Level, Levels};

use super::style;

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
            Self::Right => "Just right. Hard playing peaks around \u{2212}10 dB.",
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

/// A meter with its gain, laid out from right to left. Returns the gain's
/// response.
pub fn show(
    ui: &mut Ui,
    name: &str,
    gauge: &Gauge,
    gain: &mut f32,
    range: RangeInclusive<f32>,
    width: f32,
    is_input: bool,
) -> egui::Response {
    let field = DragValue::new(gain)
        .range(range)
        .speed(0.1)
        .custom_formatter(|value, _| {
            let rounded = (value * 10.0).round() / 10.0 + 0.0;
            format!("{rounded:+.1} dB")
        })
        .custom_parser(|text| {
            let text = text.trim().to_lowercase().replace('\u{2212}', "-");
            text.trim_end_matches("db").trim().parse().ok()
        });
    ui.spacing_mut().button_padding = vec2(6.0, 2.0);
    ui.spacing_mut().interact_size = vec2(66.0, 24.0);
    let response = ui
        .add(field)
        .on_hover_cursor(egui::CursorIcon::ResizeHorizontal)
        .accessible_name(format!("{name} gain"));
    ui.add_space(4.0);
    let (rect, bar) = ui.allocate_exact_size(vec2(width, 24.0), Sense::hover());
    bar.widget_info(|| {
        let text = format!("{name} level, peak {:.0} dB", gauge.top.0);
        WidgetInfo::labeled(Role::Meter, true, text)
    });
    paint(ui, rect, gauge, is_input);
    ui.add_space(4.0);
    ui.label(RichText::new(name).size(11.0).color(style::MUTED));
    response | bar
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
