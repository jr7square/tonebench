//! Note lengths, and parameters that follow the tempo.

use std::{fmt, str::FromStr};

use tonebench_dsp::{Descriptor, ParamSpec};

use crate::motion::Notch;

/// Lengths offered, as fractions of a whole note.
pub const DIVISIONS: [u8; 6] = [1, 2, 4, 8, 16, 32];

/// What is done to a plain note length.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feel {
    /// Nothing.
    Straight,
    /// Half as long again.
    Dotted,
    /// Three in the time of two.
    Triplet,
}

impl Feel {
    /// Every feel.
    pub const ALL: [Self; 3] = [Self::Straight, Self::Dotted, Self::Triplet];
}

/// A note length, such as a dotted eighth.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Note {
    /// Usually one of [`DIVISIONS`].
    pub division: u8,
    /// Dotted, triplet or neither.
    pub feel: Feel,
}

impl Note {
    /// The most popular echo in worship and stadium rock.
    pub const DOTTED_EIGHTH: Self = Self {
        division: 8,
        feel: Feel::Dotted,
    };

    /// Every note length.
    pub fn all() -> impl Iterator<Item = Self> {
        DIVISIONS
            .into_iter()
            .flat_map(|division| Feel::ALL.map(|feel| Self { division, feel }))
    }

    /// Length in milliseconds at a tempo.
    #[must_use]
    pub fn milliseconds(self, tempo: f32) -> f32 {
        let beats = 4.0 / f32::from(self.division);
        let beats = match self.feel {
            Feel::Straight => beats,
            Feel::Dotted => beats * 1.5,
            Feel::Triplet => beats * 2.0 / 3.0,
        };
        60_000.0 / tempo * beats
    }
}

/// Writes it the way presets do: `1/8`, `1/8.` or `1/8T`.
impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mark = match self.feel {
            Feel::Straight => "",
            Feel::Dotted => ".",
            Feel::Triplet => "T",
        };
        write!(f, "1/{}{mark}", self.division)
    }
}

/// Not a note length.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
#[error("not a note length")]
pub struct NotANote;

impl FromStr for Note {
    type Err = NotANote;

    fn from_str(text: &str) -> Result<Self, NotANote> {
        let text = text.trim().strip_prefix("1/").ok_or(NotANote)?;
        let digits = text.trim_end_matches(|c: char| !c.is_ascii_digit());
        let feel = match text[digits.len()..].trim() {
            "" => Feel::Straight,
            "." | "d" | "D" => Feel::Dotted,
            "t" | "T" => Feel::Triplet,
            _ => return Err(NotANote),
        };
        let division = digits.parse().map_err(|_| NotANote)?;
        if DIVISIONS.contains(&division) {
            Ok(Self { division, feel })
        } else {
            Err(NotANote)
        }
    }
}

/// What a parameter does at a note length.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Synced {
    /// The value to use.
    pub value: f32,
    /// Octaves the note had to be moved to fit the parameter's range: how often
    /// it was doubled, or halved if negative.
    pub octaves: i32,
}

/// Whether a parameter can follow the tempo.
#[must_use]
pub fn can_follow(spec: &ParamSpec) -> bool {
    matches!(
        (spec.id, spec.unit),
        ("time" | "time_right" | "pre_delay", "ms") | ("rate" | "speed" | "intensity", "Hz")
    ) || is_marks(spec)
}

/// Whether it is the speed of the Firefly, whose knob has marks from 0 to 10 like the
/// amplifier it comes from.
fn is_marks(spec: &ParamSpec) -> bool {
    (spec.id, spec.unit) == ("speed", "")
}

/// The parameters that make an effect a matter of tempo: the times of echoes and
/// the speeds of modulation. A pre-delay can follow the tempo too, but few want that.
#[must_use]
pub fn of_tempo(effect: &Descriptor) -> Vec<usize> {
    let params = effect.params.iter().enumerate();
    let wanted = params.filter(|(_, spec)| can_follow(spec) && spec.id != "pre_delay");
    wanted.map(|(index, _)| index).collect()
}

/// The value at which a parameter takes this many milliseconds, if it can.
fn value_at(spec: &ParamSpec, milliseconds: f32) -> Option<f32> {
    if is_marks(spec) {
        return tonebench_dsp::firefly_speed(1000.0 / milliseconds);
    }
    let value = if spec.unit == "Hz" {
        1000.0 / milliseconds
    } else {
        milliseconds
    };
    (spec.min..=spec.max).contains(&value).then_some(value)
}

/// The value for a note length. If it is out of range, the nearest octave of
/// the note that fits is used, so that it still fits the music.
#[must_use]
pub fn sync(spec: &ParamSpec, note: Note, tempo: f32) -> Synced {
    let length = note.milliseconds(tempo);
    // No parameter is more than ten octaves away from any note.
    let octaves = (0..=10).flat_map(|distance| [distance, -distance]);
    let mut fitting = octaves.filter_map(|octaves| {
        let value = value_at(spec, length * 2.0_f32.powi(octaves))?;
        Some(Synced { value, octaves })
    });
    fitting.next().unwrap_or(Synced {
        value: spec.default,
        octaves: 0,
    })
}

/// The note that is heard after moving `note` by octaves. It can be shorter than
/// those in [`DIVISIONS`].
#[must_use]
pub fn heard(note: Note, octaves: i32) -> Note {
    let division = f32::from(note.division) * 2.0_f32.powi(-octaves);
    Note {
        division: division as u8,
        ..note
    }
}

/// The note length closest to a value, of those that fit without being moved.
#[must_use]
pub fn nearest(spec: &ParamSpec, value: f32, tempo: f32) -> Option<Note> {
    let distance = |note: &Note| {
        let synced = sync(spec, *note, tempo);
        (synced.value / value.max(0.01)).ln().abs()
    };
    fitting(spec, tempo).min_by(|a, b| distance(a).total_cmp(&distance(b)))
}

/// The next note length with a higher or lower value. Stays at the ends.
#[must_use]
pub fn next(spec: &ParamSpec, note: Note, tempo: f32, up: bool) -> Note {
    let value = |note: Note| sync(spec, note, tempo).value;
    let now = value(note);
    let beyond = fitting(spec, tempo).filter(|other| {
        if up {
            value(*other) > now * 1.001
        } else {
            value(*other) < now / 1.001
        }
    });
    let closest = beyond.min_by(|a, b| {
        let distance = |note: &Note| (value(*note) - now).abs();
        distance(a).total_cmp(&distance(b))
    });
    closest.unwrap_or(note)
}

/// How far a wheel notch turns a knob that follows the tempo: to the next note.
#[must_use]
pub fn notch(spec: &ParamSpec, note: Note, tempo: f32) -> Notch {
    let travel = |note| spec.to_travel(sync(spec, note, tempo).value);
    let to_next = |up| (travel(next(spec, note, tempo, up)) - travel(note)).abs();
    Notch {
        up: [to_next(true); 2],
        down: [to_next(false); 2],
        whole: true,
    }
}

fn fitting(spec: &ParamSpec, tempo: f32) -> impl Iterator<Item = Note> {
    Note::all().filter(move |note| sync(spec, *note, tempo).octaves == 0)
}

/// The note length to start with when a parameter begins to follow the tempo.
#[must_use]
pub fn first_choice(effect: &Descriptor, spec: &ParamSpec, value: f32, tempo: f32) -> Note {
    let plain = |division| Note {
        division,
        feel: Feel::Straight,
    };
    match (effect.id, spec.id) {
        ("delay" | "digital" | "dual_delay", "time") => Note::DOTTED_EIGHTH,
        ("dual_delay", "time_right") | ("reverse", "time") => plain(4),
        // Between left and right, so each side repeats every quarter.
        ("ping_pong", "time") => plain(8),
        _ => nearest(spec, value, tempo).unwrap_or(Note::DOTTED_EIGHTH),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(effect: &str, param: &str) -> &'static ParamSpec {
        let effect = tonebench_dsp::find_effect(effect).unwrap();
        effect.params.iter().find(|spec| spec.id == param).unwrap()
    }

    fn note(text: &str) -> Note {
        text.parse().unwrap()
    }

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < b.abs() * 1e-5
    }

    #[test]
    fn notes_have_the_right_length() {
        for (text, tempo, expected) in [
            ("1/4", 120.0, 500.0),
            ("1/1", 60.0, 4000.0),
            ("1/8.", 120.0, 375.0),
            ("1/8T", 120.0, 500.0 / 3.0),
            ("1/8.", 72.0, 625.0),
            ("1/32", 150.0, 50.0),
        ] {
            let length = note(text).milliseconds(tempo);
            assert!(close(length, expected), "{text} at {tempo}: {length}");
        }
        assert!(close(
            sync(spec("tremolo", "rate"), note("1/8"), 120.0).value,
            4.0
        ));
        assert!(close(
            sync(spec("chorus", "rate"), note("1/2."), 90.0).value,
            0.5
        ));
    }

    #[test]
    fn notes_survive_being_written() {
        assert_eq!(Note::all().count(), 18);
        for note in Note::all() {
            assert_eq!(note.to_string().parse(), Ok(note));
        }
        assert_eq!(" 1/8t".parse(), Ok(note("1/8T")));
        for nonsense in [
            "", "8", "1/", "1/3", "1/8..", "2/4", "1/8x", "1/256", "1/ 8",
        ] {
            assert_eq!(nonsense.parse::<Note>(), Err(NotANote), "{nonsense}");
        }
    }

    #[test]
    fn notes_out_of_range_move_by_the_fewest_octaves() {
        let time = spec("delay", "time");
        // Four seconds do not fit into a delay of two.
        let whole = sync(time, note("1/1"), 60.0);
        assert_eq!((whole.value, whole.octaves), (2000.0, -1));
        assert_eq!(heard(note("1/1"), whole.octaves), note("1/2"));
        let slowest = sync(time, note("1/1."), 30.0);
        assert_eq!((slowest.value, slowest.octaves), (1500.0, -3));
        assert_eq!(heard(note("1/1."), -3), note("1/8."));
        let shortest = sync(time, note("1/32T"), 300.0);
        assert!(close(shortest.value, 100.0 / 3.0) && shortest.octaves == 1);
        assert_eq!(heard(note("1/32T"), 1), note("1/16T"));

        for effect in crate::app::effects::all() {
            for spec in effect.params.iter().filter(|spec| can_follow(spec)) {
                for tempo in 30..=300 {
                    for note in Note::all() {
                        let synced = sync(spec, note, tempo as f32);
                        let heard = heard(note, synced.octaves).milliseconds(tempo as f32);
                        assert!((spec.min..=spec.max).contains(&synced.value));
                        let close = value_at(spec, heard).is_some_and(|value| {
                            (synced.value - value).abs() < 0.01 * value + 1e-3
                        });
                        assert!(close, "{} {note} {tempo}", effect.id);
                    }
                }
            }
        }
    }

    #[test]
    fn stepping_goes_through_every_length_in_order() {
        let time = spec("delay", "time");
        let mut notes = vec![note("1/32T")];
        loop {
            let last = notes[notes.len() - 1];
            let next = next(time, last, 120.0, true);
            if next == last {
                break;
            }
            notes.push(next);
        }
        let names: Vec<_> = notes.iter().map(Note::to_string).collect();
        // A dotted whole note is too long here.
        assert_eq!(
            names,
            [
                "1/32T", "1/32", "1/16T", "1/32.", "1/16", "1/8T", "1/16.", "1/8", "1/4T", "1/8.",
                "1/4", "1/2T", "1/4.", "1/2", "1/1T", "1/2.", "1/1"
            ]
        );
        for pair in notes.windows(2) {
            assert_eq!(next(time, pair[1], 120.0, false), pair[0]);
        }
        // Turning up a rate makes the notes shorter.
        let rate = spec("tremolo", "rate");
        assert_eq!(next(rate, note("1/8"), 120.0, true), note("1/16."));
    }

    #[test]
    fn everything_with_a_beat_can_follow_the_tempo() {
        use tonebench_dsp::Kind;
        // These have no control for how fast they are: a switch between two speeds, a
        // choice of four settings, and the unsteadiness of a tape.
        let steady = ["rotary", "galilean", "cassette"];
        for effect in crate::app::effects::all() {
            let has_beat = matches!(
                effect.kind,
                Kind::Delay | Kind::Chorus | Kind::Flanger | Kind::Phaser | Kind::Tremolo
            );
            let expected = has_beat && !steady.contains(&effect.id);
            assert_eq!(!of_tempo(effect).is_empty(), expected, "{}", effect.id);
            for param in of_tempo(effect) {
                let spec = &effect.params[param];
                let note = first_choice(effect, spec, spec.default, 120.0);
                assert_eq!(sync(spec, note, 120.0).octaves, 0, "{}", effect.id);
            }
        }
        // Twice a second is too slow for the Firefly, four times is not.
        let speed = spec("firefly", "speed");
        assert_eq!(sync(speed, note("1/4"), 120.0).octaves, -1);
        assert!(sync(speed, note("1/8"), 120.0).value < 1.0);
    }

    #[test]
    fn following_starts_near_the_current_value() {
        let find = |id| tonebench_dsp::find_effect(id).unwrap();
        let start = |effect, param, value| {
            first_choice(find(effect), spec(effect, param), value, 120.0).to_string()
        };
        assert_eq!(start("delay", "time", 40.0), "1/8.");
        assert_eq!(start("dual_delay", "time", 40.0), "1/8.");
        assert_eq!(start("dual_delay", "time_right", 40.0), "1/4");
        assert_eq!(start("tremolo", "rate", 4.5), "1/8");
        assert_eq!(start("reverb", "pre_delay", 0.0), "1/32T");
    }
}
