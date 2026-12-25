//! Notes, and which of them the strings of an instrument should have.

/// The strings of an instrument.
#[derive(Debug, PartialEq, Eq)]
pub struct Tuning {
    /// Stable identifier used in the settings.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Note of each string as a MIDI number, thickest first. Empty means that
    /// any note will do.
    pub strings: &'static [u8],
    /// Whether black keys are named after the note above.
    pub flats: bool,
}

/// Tunings offered. The first is the default.
pub const TUNINGS: [Tuning; 11] = [
    tuning("standard", "Standard", &[40, 45, 50, 55, 59, 64]),
    Tuning {
        flats: true,
        ..tuning(
            "half-step-down",
            "Half step down",
            &[39, 44, 49, 54, 58, 63],
        )
    },
    tuning("drop-d", "Drop D", &[38, 45, 50, 55, 59, 64]),
    tuning("drop-c", "Drop C", &[36, 43, 48, 53, 57, 62]),
    tuning("open-g", "Open G", &[38, 43, 50, 55, 59, 62]),
    tuning("open-d", "Open D", &[38, 45, 50, 54, 57, 62]),
    tuning("dadgad", "DADGAD", &[38, 45, 50, 55, 57, 62]),
    tuning("seven-string", "7-string", &[35, 40, 45, 50, 55, 59, 64]),
    tuning("bass-4", "4-string bass", &[28, 33, 38, 43]),
    tuning("bass-5", "5-string bass", &[23, 28, 33, 38, 43]),
    tuning("chromatic", "Chromatic", &[]),
];

const fn tuning(id: &'static str, name: &'static str, strings: &'static [u8]) -> Tuning {
    Tuning {
        id,
        name,
        strings,
        flats: false,
    }
}

/// Finds a tuning by identifier; unknown ones become the default.
#[must_use]
pub fn index_of(id: &str) -> usize {
    let found = TUNINGS.iter().position(|tuning| tuning.id == id);
    found.unwrap_or_default()
}

/// How a note differs from its letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accidental {
    /// Not at all.
    Natural,
    /// A semitone higher.
    Sharp,
    /// A semitone lower.
    Flat,
}

/// A note's letter, whether it is raised or lowered from that, and its octave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoteName {
    /// `C` to `B`.
    pub letter: char,
    /// Raised or lowered.
    pub accidental: Accidental,
    /// Scientific octave: the A at 440 Hz is in the fourth.
    pub octave: i32,
}

impl NoteName {
    /// Names a MIDI note.
    #[must_use]
    pub fn new(note: i32, flats: bool) -> Self {
        let natural = |note: i32| match note.rem_euclid(12) {
            0 => Some('C'),
            2 => Some('D'),
            4 => Some('E'),
            5 => Some('F'),
            7 => Some('G'),
            9 => Some('A'),
            11 => Some('B'),
            _ => None,
        };
        let (letter, accidental) = match natural(note) {
            Some(letter) => (letter, Accidental::Natural),
            None if flats => (natural(note + 1).unwrap_or('C'), Accidental::Flat),
            None => (natural(note - 1).unwrap_or('C'), Accidental::Sharp),
        };
        Self {
            letter,
            accidental,
            octave: note.div_euclid(12) - 1,
        }
    }

    /// The name for a screen reader.
    #[must_use]
    pub fn spoken(self) -> String {
        let accidental = match self.accidental {
            Accidental::Natural => "",
            Accidental::Sharp => " sharp",
            Accidental::Flat => " flat",
        };
        format!("{}{accidental} {}", self.letter, self.octave)
    }
}

/// In plain letters, because the interface's font has no musical signs.
impl std::fmt::Display for NoteName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let accidental = match self.accidental {
            Accidental::Natural => "",
            Accidental::Sharp => "#",
            Accidental::Flat => "b",
        };
        write!(f, "{}{accidental}", self.letter)
    }
}

/// Converts a frequency to a MIDI note with a fraction. `reference` is the
/// frequency of the A above middle C.
#[must_use]
pub fn position(frequency: f32, reference: f32) -> f64 {
    69.0 + 12.0 * (f64::from(frequency) / f64::from(reference)).log2()
}

impl Tuning {
    /// The string that is meant by a note, as an index.
    #[must_use]
    pub fn nearest(&self, position: f64) -> Option<usize> {
        let distance = |string: &u8| (position - f64::from(*string)).abs();
        let strings = self.strings.iter().enumerate();
        strings
            .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)))
            .map(|(index, _)| index)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_have_their_usual_names() {
        let names = |id: &str| {
            let tuning = &TUNINGS[index_of(id)];
            assert_eq!(tuning.id, id);
            let names = tuning.strings.iter();
            names
                .map(|note| {
                    let name = NoteName::new(i32::from(*note), tuning.flats);
                    format!("{name}{}", name.octave)
                })
                .collect::<Vec<_>>()
                .join(" ")
        };
        assert_eq!(names("standard"), "E2 A2 D3 G3 B3 E4");
        assert_eq!(names("half-step-down"), "Eb2 Ab2 Db3 Gb3 Bb3 Eb4");
        assert_eq!(names("drop-d"), "D2 A2 D3 G3 B3 E4");
        assert_eq!(names("drop-c"), "C2 G2 C3 F3 A3 D4");
        assert_eq!(names("open-g"), "D2 G2 D3 G3 B3 D4");
        assert_eq!(names("open-d"), "D2 A2 D3 F#3 A3 D4");
        assert_eq!(names("dadgad"), "D2 A2 D3 G3 A3 D4");
        assert_eq!(names("seven-string"), "B1 E2 A2 D3 G3 B3 E4");
        assert_eq!(names("bass-4"), "E1 A1 D2 G2");
        assert_eq!(names("bass-5"), "B0 E1 A1 D2 G2");
        assert_eq!(index_of("from a later version"), 0);
    }

    #[test]
    fn notes_follow_the_reference() {
        assert_eq!(position(440.0, 440.0), 69.0);
        assert!((position(82.41, 440.0) - 40.0).abs() < 1e-3);
        assert!((position(432.0, 432.0) - 69.0).abs() < 1e-9);
        assert_eq!(TUNINGS[0].nearest(41.9), Some(0));
        assert_eq!(TUNINGS[0].nearest(70.0), Some(5));
        assert_eq!(TUNINGS[index_of("chromatic")].nearest(70.0), None);
    }
}
