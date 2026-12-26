//! Parameter values as players see them.
//!
//! Nearly every knob reads from 0 to 10, like the dial of an amp, whatever it means
//! to the effect: 10 is all the way up. [`Scale::of`] has the few that say more.
//! This is only for show. Presets and effects have the real values, which stay
//! exact until the player changes them.

use tonebench_dsp::ParamSpec;

use super::notes::{Note, can_follow};
pub use crate::gear::is_switch;
use crate::motion::Notch;

/// Travel from one end of the dial to the other, in its numbers.
const DIAL: f32 = 10.0;
/// Travel of a normal step: half a number on the dial.
pub const COARSE: f32 = 0.05;
/// Travel of a fine step: the smallest change that can be seen on the dial.
pub const FINE: f32 = 0.01;

/// What the numbers of a parameter mean to the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scale {
    /// From 0 to 10.
    Dial,
    /// How much of the effect there is next to the dry sound.
    Percent,
    /// Off or on.
    Switch,
    /// A choice with a number or a name.
    Mode,
    /// Between left and right.
    Pan,
    /// Echoes and gaps, which have to fit the music.
    Milliseconds,
    /// How long a reverb rings.
    Seconds,
}

impl Scale {
    fn of(spec: &ParamSpec) -> Self {
        match (spec.id, spec.unit) {
            _ if is_switch(spec) => Self::Switch,
            ("mode", _) => Self::Mode,
            ("mix" | "mixer" | "blend", _) => Self::Percent,
            ("pan_a" | "pan_b", _) => Self::Pan,
            ("time" | "time_right" | "pre_delay", "ms") => Self::Milliseconds,
            ("decay", "s") => Self::Seconds,
            _ => Self::Dial,
        }
    }

    /// How many places a normal and a fine step can land on for every whole number.
    fn places(self) -> [f32; 2] {
        match self {
            Self::Dial | Self::Seconds => [10.0, 10.0],
            Self::Percent | Self::Switch | Self::Mode => [1.0, 1.0],
            Self::Pan => [0.2, 1.0],
            Self::Milliseconds => [0.1, 1.0],
        }
    }
}

/// Names of the modes of an effect, which are printed around its knob.
fn mode_names(spec: &ParamSpec) -> &'static [&'static str] {
    match spec.max as usize {
        3 => &["LP", "BP", "HP"],
        _ => &["1", "2", "3", "4", "5", "6", "7"],
    }
}

/// Whether a parameter has nothing between its positions.
#[must_use]
pub fn has_detents(spec: &ParamSpec) -> bool {
    Scale::of(spec) == Scale::Mode
}

fn round(number: f32, places: f32) -> f32 {
    // Adding zero turns -0.0 into 0.0.
    (number * places).round() / places + 0.0
}

/// A value as the number the player sees, but not rounded.
fn exact_number(spec: &ParamSpec, value: f32) -> f32 {
    match Scale::of(spec) {
        Scale::Dial => DIAL * spec.to_travel(value),
        Scale::Percent => 100.0 * spec.to_travel(value),
        _ => spec.clamp(value),
    }
}

/// A value as the number the player sees.
#[must_use]
pub fn number(spec: &ParamSpec, value: f32) -> f32 {
    let [_, fine] = Scale::of(spec).places();
    round(exact_number(spec, value), fine)
}

/// The value behind a number the player sees. It is within the parameter's range.
#[must_use]
pub fn from_number(spec: &ParamSpec, number: f32) -> f32 {
    match Scale::of(spec) {
        Scale::Dial if number.is_finite() => spec.from_travel(number / DIAL),
        Scale::Percent if number.is_finite() => spec.from_travel(number / 100.0),
        _ => spec.clamp(number),
    }
}

/// Writes a value the way the player sees it.
#[must_use]
pub fn format(spec: &ParamSpec, value: f32) -> String {
    let number = number(spec, value);
    match Scale::of(spec) {
        Scale::Dial => format!("{number:.1}"),
        Scale::Percent => format!("{number:.0} %"),
        Scale::Switch => if value < 0.5 { "Off" } else { "On" }.to_owned(),
        Scale::Mode => {
            let mut names = mode_names(spec).iter();
            names
                .nth((number - spec.min) as usize)
                .copied()
                .unwrap_or_default()
                .to_owned()
        }
        Scale::Pan => match (number.abs(), number < 0.0) {
            (0.0, _) => "Center".to_owned(),
            (amount, true) => format!("{amount} L"),
            (amount, false) => format!("{amount} R"),
        },
        Scale::Milliseconds => format!("{number:.0} ms"),
        Scale::Seconds => format!("{number:.1} s"),
    }
}

/// The value one step up or down, which lands on a round number.
#[must_use]
pub fn step(spec: &ParamSpec, value: f32, up: bool, fine: bool) -> f32 {
    let scale = Scale::of(spec);
    let sign = if up { 1.0 } else { -1.0 };
    let start = number(spec, value);
    let [coarse_places, fine_places] = scale.places();
    let next = if fine {
        start + sign / fine_places
    } else {
        let travel = match scale {
            // The whole range is long, and what is wanted is a small part of it.
            Scale::Milliseconds | Scale::Seconds => COARSE / 2.0,
            _ => COARSE,
        };
        let travel = spec.to_travel(from_number(spec, start)) + sign * travel;
        let far = exact_number(spec, spec.from_travel(travel));
        let (far, near) = (
            round(far, coarse_places),
            round(start + sign / coarse_places, fine_places),
        );
        if up { far.max(near) } else { far.min(near) }
    };
    from_number(spec, next)
}

/// How far a wheel notch turns a knob from here.
#[must_use]
pub fn notch(spec: &ParamSpec, value: f32) -> Notch {
    let travel = |up, fine| {
        let next = spec.to_travel(step(spec, value, up, fine));
        (next - spec.to_travel(value)).abs()
    };
    Notch {
        up: [travel(true, false), travel(true, true)],
        down: [travel(false, false), travel(false, true)],
        whole: has_detents(spec),
    }
}

/// Something a player typed for a parameter.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Entry {
    /// A value.
    Value(f32),
    /// A note length to follow.
    Note(Note),
}

/// Reads a value or, if the parameter can follow the tempo, a note length.
#[must_use]
pub fn parse_entry(spec: &ParamSpec, text: &str) -> Option<Entry> {
    let note = text.parse().ok().filter(|_| can_follow(spec));
    note.map(Entry::Note)
        .or_else(|| parse(spec, text).map(Entry::Value))
}

/// Reads what a player types: a number as it is shown, such as `7.5`, or a real
/// value with its unit, such as `3.5k`, `-6 dB` or `1,2 s`. The result is within the
/// parameter's range. On a dial or a percentage, a number without a unit has to be on it, because
/// someone who types 440 there does not mean all the way up.
#[must_use]
pub fn parse(spec: &ParamSpec, text: &str) -> Option<f32> {
    let scale = Scale::of(spec);
    let text = text
        .trim()
        .replace(',', ".")
        .replace('\u{2212}', "-")
        .to_lowercase();
    match (scale, text.as_str()) {
        (Scale::Switch, "off") => return Some(0.0),
        (Scale::Switch, "on") => return Some(1.0),
        (Scale::Pan, "c" | "center" | "centre") => return Some(0.0),
        (Scale::Mode, name) => {
            let mut names = mode_names(spec).iter();
            if let Some(index) = names.position(|known| known.eq_ignore_ascii_case(name)) {
                return Some(spec.clamp(index as f32 + spec.min));
            }
        }
        _ => {}
    }
    let split = text
        .find(|c: char| !(c.is_ascii_digit() || "+-. ".contains(c)))
        .unwrap_or(text.len());
    let (number, suffix) = text.split_at(split);
    let number: f32 = number.replace(' ', "").parse().ok()?;
    let unit = spec.unit.to_lowercase();
    let factor = match (suffix.trim(), unit.as_str()) {
        ("", _) => {
            let is_on_it = match scale {
                Scale::Dial => (0.0..=DIAL).contains(&number),
                Scale::Percent => (0.0..=100.0).contains(&number),
                _ => true,
            };
            return is_on_it.then(|| from_number(spec, number));
        }
        ("%", _) if scale == Scale::Percent => return Some(from_number(spec, number)),
        (suffix, unit) if suffix == unit => 1.0,
        ("k" | "khz", "hz") => 1000.0,
        ("s" | "sec", "ms") => 1000.0,
        ("ms", "s") => 0.001,
        ("\u{b0}", "deg") => 1.0,
        ("l" | "left", "%") if scale == Scale::Pan => -1.0,
        ("r" | "right", "%") if scale == Scale::Pan => 1.0,
        _ => return None,
    };
    let value = number * factor;
    value.is_finite().then(|| spec.clamp(value))
}

#[cfg(test)]
mod tests {
    use tonebench_dsp::Taper;

    use super::*;

    fn spec(id: &'static str, unit: &'static str, min: f32, max: f32) -> ParamSpec {
        ParamSpec {
            id,
            name: "X",
            unit,
            min,
            max,
            default: min,
            taper: Taper::Linear,
        }
    }

    fn every_param() -> impl Iterator<Item = (&'static str, &'static ParamSpec)> {
        let params = |effect: &'static tonebench_dsp::Descriptor| {
            effect.params.iter().map(|spec| (effect.id, spec))
        };
        crate::app::effects::all().flat_map(params)
    }

    fn positions(spec: &ParamSpec) -> impl Iterator<Item = f32> {
        (0..=1000).map(|i| {
            let value = spec.from_travel(i as f32 / 1000.0);
            let is_whole = is_switch(spec) || has_detents(spec);
            if is_whole { value.round() } else { value }
        })
    }

    #[test]
    fn formats_like_a_dial() {
        let level = spec("level", "dB", -60.0, 6.0);
        for (value, expected) in [
            (-60.0, "0.0"),
            (-1000.0, "0.0"),
            (-27.0, "5.0"),
            (5.7, "10.0"),
            (6.0, "10.0"),
        ] {
            assert_eq!(format(&level, value), expected);
        }
        for (id, unit, value, expected) in [
            ("time", "ms", 420.4, "420 ms"),
            ("time", "ms", 1999.7, "2000 ms"),
            ("pre_delay", "ms", 0.0, "0 ms"),
            ("decay", "s", 2.84, "2.8 s"),
            ("decay", "s", 60.0, "60.0 s"),
            ("mode", "", 3.0, "4"),
        ] {
            assert_eq!(format(&spec(id, unit, 0.0, 2000.0), value), expected);
        }
    }

    /// The rule for all gear, so that new gear follows it as well. Whoever wants an
    /// exception has to add it here.
    #[test]
    fn every_knob_reads_from_0_to_10_or_has_a_good_reason() {
        let one_decimal = |text: &str| {
            let (whole, decimal) = text.split_once('.').unwrap();
            decimal.len() == 1
                && decimal.parse::<u8>().is_ok()
                && whole.parse::<u8>().unwrap().to_string() == whole
        };
        for (effect, spec) in every_param() {
            for value in positions(spec) {
                let text = format(spec, value);
                let is_good = match (spec.id, text.split_once(' ')) {
                    ("time" | "time_right" | "pre_delay", Some((number, "ms"))) => {
                        number.parse::<u16>().is_ok()
                    }
                    ("decay", Some((number, "s"))) => one_decimal(number),
                    ("mix" | "mixer" | "blend", Some((number, "%"))) => {
                        number.parse::<u8>().is_ok_and(|number| number <= 100)
                    }
                    ("pan_a" | "pan_b", None) => text == "Center",
                    ("pan_a" | "pan_b", Some((number, "L" | "R"))) => number.parse::<u8>().is_ok(),
                    ("mode", None) if effect == "toucan" => {
                        ["LP", "BP", "HP"].contains(&text.as_str())
                    }
                    ("mode", None) => text.parse::<u8>().is_ok(),
                    _ if is_switch(spec) => text == "Off" || text == "On",
                    (_, None) => one_decimal(&text) && text.parse::<f32>().unwrap() <= 10.0,
                    _ => false,
                };
                assert!(is_good, "{effect} {}: {value} reads {text}", spec.id);
            }
            let expected = match Scale::of(spec) {
                Scale::Dial => ["0.0", "10.0"],
                Scale::Percent => ["0 %", "100 %"],
                _ => continue,
            };
            let ends = [spec.min, spec.max].map(|value| format(spec, value));
            assert_eq!(ends, expected, "{effect} {}", spec.id);
        }
    }

    #[test]
    fn what_boosts_and_cuts_alike_is_neutral_in_the_middle() {
        let mut count = 0;
        for (effect, spec) in every_param() {
            if spec.min == -spec.max && Scale::of(spec) == Scale::Dial {
                assert_eq!(format(spec, 0.0), "5.0", "{effect} {}", spec.id);
                count += 1;
            }
        }
        assert!(count > 10);
    }

    #[test]
    fn every_formatted_value_can_be_typed_back() {
        for (effect, spec) in every_param() {
            let what = format!("{effect} {}", spec.id);
            for value in positions(spec) {
                let text = format(spec, value);
                let read = parse(spec, &text).unwrap_or(f32::NAN);
                assert_eq!(format(spec, read), text, "{what}: {value}");
                // Half of what the last digit stands for.
                let [_, places] = Scale::of(spec).places();
                let error = (exact_number(spec, read) - exact_number(spec, value)).abs();
                assert!(error < 0.501 / places, "{what}: {value} became {text}");
            }
        }
    }

    #[test]
    fn reads_what_players_type() {
        let mut hz = spec("tone", "Hz", 20.0, 20_000.0);
        hz.taper = Taper::Log;
        assert_eq!(parse(&hz, "0"), Some(20.0));
        assert_eq!(parse(&hz, " 10,0 "), Some(20_000.0));
        assert!((parse(&hz, "5").unwrap() - 632.46).abs() < 0.1);
        // Those who know the real value can say so.
        assert_eq!(parse(&hz, " 3.5k "), Some(3500.0));
        assert_eq!(parse(&hz, "3,5 kHz"), Some(3500.0));
        assert_eq!(parse(&hz, "440 hz"), Some(440.0));
        assert_eq!(parse(&hz, "99999 Hz"), Some(20_000.0));
        let db = spec("level", "dB", -60.0, 24.0);
        assert_eq!(parse(&db, "+3 db"), Some(3.0));
        assert_eq!(parse(&db, "\u{2212}6dB"), Some(-6.0));
        let nonsense = [
            "", "loud", "3 kHz", "--3", "1.2.3", "nan", "inf", "440", "-6", "10.1",
        ];
        for text in nonsense {
            assert_eq!(parse(&db, text), None, "{text}");
        }
        let time = spec("time", "ms", 20.0, 2000.0);
        assert_eq!(parse(&time, "250"), Some(250.0));
        assert_eq!(parse(&time, "1.2 s"), Some(1200.0));
        assert_eq!(parse(&time, "5000"), Some(2000.0));
    }

    #[test]
    fn a_blend_is_a_percentage_whatever_its_range() {
        for blend in [spec("mix", "%", 0.0, 100.0), spec("blend", "", 0.0, 10.0)] {
            let half = blend.max / 2.0;
            assert_eq!(format(&blend, half), "50 %");
            for text in ["50", "50%", "50 %"] {
                assert_eq!(parse(&blend, text), Some(half), "{text}");
            }
            assert_eq!(parse(&blend, "150"), None);
            let next = |fine| format(&blend, step(&blend, half, true, fine));
            assert_eq!([next(false), next(true)], ["55 %", "51 %"]);
        }
    }

    #[test]
    fn mixer_settings_read_like_a_desk() {
        let find = |id| {
            let mut params = tonebench_engine::SPLIT.params.iter();
            params.find(|spec| spec.id == id).unwrap()
        };
        let pan = find("pan_a");
        for (value, text) in [(-100.0, "100 L"), (0.0, "Center"), (35.0, "35 R")] {
            assert_eq!(format(pan, value), text);
            assert_eq!(parse(pan, text), Some(value));
        }
        assert_eq!(format(pan, -0.2), "Center");
        assert_eq!(parse(pan, "-20"), Some(-20.0));
        assert_eq!(format(find("invert_b"), 1.0), "On");
    }

    #[test]
    fn note_lengths_can_be_typed_only_where_they_make_sense() {
        let delay = tonebench_dsp::find_effect("delay").unwrap().params;
        let [time, feedback] = [&delay[0], &delay[1]];
        let dotted = Some(Entry::Note(Note::DOTTED_EIGHTH));
        assert_eq!(parse_entry(time, "1/8."), dotted);
        assert_eq!(parse_entry(time, "250"), Some(Entry::Value(250.0)));
        assert_eq!(parse_entry(feedback, "1/8."), None);
    }

    /// Every step can be seen, and a fine one is the smallest that can.
    #[test]
    fn steps_are_tidy_and_never_stuck() {
        for (effect, spec) in every_param().filter(|(_, spec)| !is_switch(spec)) {
            let what = format!("{effect} {}", spec.id);
            let ends = [spec.min, spec.max].map(|value| number(spec, value));
            for value in positions(spec) {
                let shown = number(spec, value);
                for (up, end) in [(false, ends[0]), (true, ends[1])] {
                    let to = |fine| number(spec, step(spec, value, up, fine));
                    let [coarse, fine] = [to(false), to(true)];
                    let [_, places] = Scale::of(spec).places();
                    let smallest = (1.0 / places).min((end - shown).abs());
                    let moved = (fine - shown).abs();
                    assert!((moved - smallest).abs() < 1e-3, "{what}: {shown} to {fine}");
                    assert!(
                        (coarse - shown).abs() > smallest - 1e-3,
                        "{what}: {shown} to {coarse}"
                    );
                    if Scale::of(spec) == Scale::Dial {
                        let moved = (coarse - shown).abs();
                        let half = 0.5_f32.min((end - shown).abs());
                        assert!((moved - half).abs() < 1e-3, "{what}: {shown} to {coarse}");
                    }
                }
            }
        }
        let delay = &tonebench_dsp::find_effect("delay").unwrap().params[0];
        assert_eq!(step(delay, 420.0, true, false), 470.0);
        assert_eq!(step(delay, 420.0, false, true), 419.0);
    }
}
