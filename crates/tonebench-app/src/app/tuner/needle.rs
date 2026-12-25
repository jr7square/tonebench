//! What the tuner says about the note it hears, kept calm but honest.

use tonebench_dsp::Pitch;

use crate::app::tuning::{NoteName, Tuning, position};

/// Closer than this to the note is in tune, in cents. Few can hear the
/// difference, and plucking harder moves a string further.
const IN_TUNE: f64 = 2.0;
/// Further than this is no longer in tune.
const OUT_OF_TUNE: f64 = 3.0;
/// How long a string must be close before it counts as in tune, so that turning
/// the peg past the note does not light it up.
const CONFIRM_SECONDS: f32 = 0.15;
/// How long until a string is marked, or its mark taken away.
const MARK_SECONDS: f32 = 0.5;
/// Time constants with which the needle follows and the display lights up and
/// goes dark, in seconds.
const FOLLOW: f32 = 0.05;
const APPEAR: f32 = 0.03;
const FADE: f32 = 0.16;
/// Turns of the strobe per second for each cent.
const STROBE_SPEED: f64 = 0.08;
/// Brightness that cannot be told from dark.
const DARK: f32 = 0.01;

/// A note and what to do about it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heard {
    /// The nearest note, as a MIDI number.
    pub note: i32,
    /// The string that is meant, if a tuning says.
    pub string: Option<usize>,
    /// Semitones from the string's note to this one.
    pub away: i32,
    /// Measured frequency in Hz.
    pub frequency: f32,
}

/// Which way to turn the peg.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Advice {
    /// The note is flat.
    Up,
    /// The note is right.
    InTune,
    /// The note is sharp.
    Down,
}

/// The moving part of the display.
#[derive(Debug, Default)]
pub struct Needle {
    /// The last note, which fades away once it is over.
    pub heard: Option<Heard>,
    /// Brightness of the note, from 0 to 1.
    pub glow: f32,
    /// Shown distance from the nearest note.
    pub cents: f64,
    /// Position of the strobe, from 0 to 1. It stands still if the note is right
    /// and moves towards the sharp side if the note is sharp.
    pub strobe: f64,
    /// Strings that have been found in tune.
    pub tuned: Vec<bool>,
    /// Whether the note is in tune.
    in_tune: bool,
    /// How long the reading has disagreed with `in_tune`, and with the string's
    /// mark.
    doubt: f32,
    unmarked: f32,
}

impl Needle {
    /// Starts again for another tuning or reference.
    pub fn reset(&mut self, strings: usize) {
        *self = Self {
            tuned: vec![false; strings],
            ..Self::default()
        };
    }

    /// Takes in what is heard now, `seconds` after the last time. `pinned` is a
    /// string the player has chosen.
    pub fn update(
        &mut self,
        pitch: Option<Pitch>,
        reference: f32,
        tuning: &Tuning,
        pinned: Option<usize>,
        seconds: f32,
    ) {
        let Some(pitch) = pitch else {
            self.glow *= (-seconds / FADE).exp();
            if self.glow < DARK {
                self.glow = 0.0;
                self.heard = None;
            }
            self.in_tune = false;
            self.doubt = 0.0;
            self.unmarked = 0.0;
            return;
        };
        let position = position(pitch.frequency, reference);
        // Stay with a note until it is clearly another one.
        let before = self.heard.filter(|_| self.glow > 0.5);
        let same = before.filter(|heard| (position - f64::from(heard.note)).abs() < 0.6);
        let note = same.map_or(position.round() as i32, |heard| heard.note);
        let string = pinned.or_else(|| tuning.nearest(position));
        let away = string.map_or(0, |string| note - i32::from(tuning.strings[string]));
        let cents = (position - f64::from(note)) * 100.0;
        if same.is_none_or(|heard| heard.string != string) {
            self.in_tune = false;
            self.doubt = 0.0;
            self.unmarked = 0.0;
        }
        if same.is_none() {
            self.cents = cents;
        }
        self.heard = Some(Heard {
            note,
            string,
            away,
            frequency: pitch.frequency,
        });
        self.glow += (1.0 - self.glow) * (1.0 - (-seconds / APPEAR).exp());
        self.cents += (cents - self.cents) * f64::from(1.0 - (-seconds / FOLLOW).exp());
        let off = (cents + f64::from(away) * 100.0).clamp(-50.0, 50.0);
        self.strobe = (self.strobe + off * STROBE_SPEED * f64::from(seconds)).rem_euclid(1.0);

        let limit = if self.in_tune { OUT_OF_TUNE } else { IN_TUNE };
        let close = away == 0 && cents.abs() <= limit;
        if close == self.in_tune {
            self.doubt = 0.0;
        } else {
            self.doubt += seconds;
            // Being wrong shows at once, being right only when it lasts.
            if self.in_tune || self.doubt >= CONFIRM_SECONDS {
                self.in_tune = close;
                self.doubt = 0.0;
            }
        }
        if let Some(mark) = string.and_then(|string| self.tuned.get_mut(string)) {
            if *mark == self.in_tune {
                self.unmarked = 0.0;
            } else {
                self.unmarked += seconds;
                if self.unmarked >= MARK_SECONDS {
                    *mark = self.in_tune;
                    self.unmarked = 0.0;
                }
            }
        }
    }

    /// What to do, if there is a note.
    pub fn advice(&self) -> Option<Advice> {
        let heard = self.heard?;
        Some(if self.in_tune {
            Advice::InTune
        } else if heard.away < 0 || heard.away == 0 && self.cents < 0.0 {
            Advice::Up
        } else {
            Advice::Down
        })
    }

    /// Shown distance from the note that is wanted, in cents.
    pub fn distance(&self) -> f64 {
        let away = self.heard.map_or(0, |heard| heard.away);
        self.cents + f64::from(away) * 100.0
    }

    /// Whether anything is lit, and so may move.
    pub fn is_lit(&self) -> bool {
        self.glow > 0.0
    }
}

impl Heard {
    /// Name of the note.
    pub fn name(&self, tuning: &Tuning) -> NoteName {
        NoteName::new(self.note, tuning.flats)
    }

    /// Name of the string's note, if that is a different one.
    pub fn wanted(&self, tuning: &Tuning) -> Option<NoteName> {
        (self.away != 0).then(|| NoteName::new(self.note - self.away, tuning.flats))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tuning::{TUNINGS, index_of};

    const FRAME: f32 = 1.0 / 144.0;

    fn pitch(note: f64) -> Option<Pitch> {
        let frequency = 440.0 * 2.0_f64.powf((note - 69.0) / 12.0);
        Some(Pitch {
            frequency: frequency as f32,
            clarity: 1.0,
        })
    }

    fn play(needle: &mut Needle, tuning: &Tuning, note: f64, seconds: f32) {
        for _ in 0..(seconds / FRAME) as usize {
            needle.update(pitch(note), 440.0, tuning, None, FRAME);
        }
    }

    fn needle(tuning: &Tuning) -> Needle {
        let mut needle = Needle::default();
        needle.reset(tuning.strings.len());
        needle
    }

    #[test]
    fn a_string_is_marked_once_it_stays_in_tune() {
        let tuning = &TUNINGS[0];
        let mut needle = needle(tuning);
        play(&mut needle, tuning, 39.8, 0.3);
        assert_eq!(needle.advice(), Some(Advice::Up));
        assert!((needle.cents + 20.0).abs() < 0.5);
        // Passing by is not enough.
        play(&mut needle, tuning, 40.0, 0.1);
        assert_eq!(needle.advice(), Some(Advice::Up));
        play(&mut needle, tuning, 40.2, 0.3);
        assert_eq!(needle.advice(), Some(Advice::Down));
        play(&mut needle, tuning, 40.01, 0.8);
        assert_eq!(needle.advice(), Some(Advice::InTune));
        assert!(needle.tuned[0]);
        // The mark outlasts the note, but not a slipping peg.
        for _ in 0..300 {
            needle.update(None, 440.0, tuning, None, FRAME);
        }
        assert!(needle.tuned[0] && !needle.is_lit() && needle.advice().is_none());
        play(&mut needle, tuning, 39.9, 0.7);
        assert!(!needle.tuned[0]);
    }

    #[test]
    fn the_right_note_on_the_wrong_string_is_not_in_tune() {
        let tuning = &TUNINGS[index_of("drop-d")];
        let mut needle = needle(tuning);
        // An E on the string that should be a D.
        play(&mut needle, tuning, 40.0, 1.0);
        let heard = needle.heard.unwrap();
        assert_eq!((heard.string, heard.away), (Some(0), 2));
        assert_eq!(needle.advice(), Some(Advice::Down));
        assert!((needle.distance() - 200.0).abs() < 0.1);
        assert_eq!(heard.wanted(tuning).unwrap().to_string(), "D");
        assert!(!needle.tuned[0]);
    }

    #[test]
    fn a_pinned_string_is_not_mistaken_for_its_neighbour() {
        let tuning = &TUNINGS[index_of("drop-c")];
        let mut needle = needle(tuning);
        // From E down to C passes closer to the G string.
        for _ in 0..20 {
            needle.update(pitch(40.0), 440.0, tuning, Some(0), FRAME);
        }
        assert_eq!(needle.heard.unwrap().away, 4);
        needle.update(pitch(40.0), 440.0, tuning, None, FRAME);
        assert_eq!(needle.heard.unwrap().string, Some(1));
    }

    #[test]
    fn the_strobe_stands_still_only_when_the_note_is_right() {
        let tuning = &TUNINGS[index_of("chromatic")];
        for (note, moved) in [(57.0, 0.0), (57.05, 0.4), (56.95, -0.4)] {
            let mut needle = needle(tuning);
            needle.strobe = 0.5;
            play(&mut needle, tuning, note, 1.0);
            let turned = needle.strobe - 0.5;
            assert!((turned - moved).abs() < 0.02, "{note}: {turned}");
        }
    }

    #[test]
    fn the_needle_does_not_flicker_between_notes() {
        let tuning = &TUNINGS[index_of("chromatic")];
        let mut needle = needle(tuning);
        play(&mut needle, tuning, 57.45, 0.3);
        play(&mut needle, tuning, 57.55, 0.3);
        assert_eq!(needle.heard.unwrap().note, 57);
        play(&mut needle, tuning, 57.7, 0.3);
        assert_eq!(needle.heard.unwrap().note, 58);
        assert!((needle.cents + 30.0).abs() < 1.0);
    }
}
