//! What the tuner says about the note it hears, kept calm but honest.

use tonebench_dsp::Pitch;

/// Closer than this to the note is in tune, in cents. Few can hear the
/// difference, and plucking harder moves a string further.
const IN_TUNE: f64 = 2.0;
/// Further than this is no longer in tune.
const OUT_OF_TUNE: f64 = 3.0;
/// How long a string must be close before it counts as in tune, so that turning
/// the peg past the note does not light it up.
const CONFIRM_SECONDS: f32 = 0.15;
/// How long a note stays after it was last heard, because a string that fades
/// out is heard on and off.
const HOLD_SECONDS: f32 = 0.2;
/// Time constants with which the needle follows and the display lights up and
/// goes dark, in seconds.
const FOLLOW: f32 = 0.05;
const APPEAR: f32 = 0.03;
const FADE: f32 = 0.16;
/// Brightness that cannot be told from dark.
const DARK: f32 = 0.03;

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
    /// The last note as a MIDI number, which fades away once it is over.
    pub note: Option<i32>,
    /// Brightness of the note, from 0 to 1.
    pub glow: f32,
    /// How far the display has turned green, from 0 to 1.
    pub green: f32,
    /// Shown distance from the nearest note.
    pub cents: f64,
    /// Whether the note is in tune.
    in_tune: bool,
    /// How long the reading has disagreed with `in_tune`.
    doubt: f32,
    /// How long nothing has been heard.
    silence: f32,
}

impl Needle {
    /// Takes in what is heard now, `seconds` after the last time.
    pub fn update(&mut self, pitch: Option<Pitch>, seconds: f32) {
        if let Some(pitch) = pitch {
            self.silence = 0.0;
            self.glow += (1.0 - self.glow) * share(seconds, APPEAR);
            self.follow(position(pitch.frequency), seconds);
        } else {
            self.silence += seconds;
            if self.silence > HOLD_SECONDS {
                self.glow *= 1.0 - share(seconds, FADE);
            }
            if self.glow < DARK {
                *self = Self::default();
            }
        }
        let green = f32::from(u8::from(self.in_tune));
        self.green += (green - self.green) * share(seconds, FOLLOW);
    }

    fn follow(&mut self, position: f64, seconds: f32) {
        // Stay with a note until it is clearly another one.
        let same = (self.note).filter(|note| (position - f64::from(*note)).abs() < 0.6);
        let note = same.unwrap_or(position.round() as i32);
        let cents = (position - f64::from(note)) * 100.0;
        if same.is_none() {
            self.note = Some(note);
            self.cents = cents;
            self.in_tune = false;
            self.doubt = 0.0;
        }
        self.cents += (cents - self.cents) * f64::from(share(seconds, FOLLOW));

        let limit = if self.in_tune { OUT_OF_TUNE } else { IN_TUNE };
        let close = cents.abs() <= limit;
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
    }

    /// What to do, if there is a note.
    pub fn advice(&self) -> Option<Advice> {
        self.note?;
        Some(if self.in_tune {
            Advice::InTune
        } else if self.cents < 0.0 {
            Advice::Up
        } else {
            Advice::Down
        })
    }

    /// Whether anything is lit, and so may move.
    pub fn is_lit(&self) -> bool {
        self.glow > 0.0
    }
}

/// How much of the way to go in this time.
fn share(seconds: f32, time_constant: f32) -> f32 {
    1.0 - (-seconds / time_constant).exp()
}

/// Converts a frequency to a MIDI note with a fraction, where the A above middle
/// C has 440 Hz.
fn position(frequency: f32) -> f64 {
    69.0 + 12.0 * (f64::from(frequency) / 440.0).log2()
}

/// Letter of a MIDI note, and whether it is sharp.
pub fn name(note: i32) -> (char, bool) {
    match note.rem_euclid(12) {
        0 => ('C', false),
        1 => ('C', true),
        2 => ('D', false),
        3 => ('D', true),
        4 => ('E', false),
        5 => ('F', false),
        6 => ('F', true),
        7 => ('G', false),
        8 => ('G', true),
        9 => ('A', false),
        10 => ('A', true),
        _ => ('B', false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: f32 = 1.0 / 144.0;

    fn pitch(note: f64) -> Option<Pitch> {
        let frequency = 440.0 * 2.0_f64.powf((note - 69.0) / 12.0);
        Some(Pitch {
            frequency: frequency as f32,
            clarity: 1.0,
        })
    }

    fn play(needle: &mut Needle, note: f64, seconds: f32) {
        for _ in 0..(seconds / FRAME) as usize {
            needle.update(pitch(note), FRAME);
        }
    }

    #[test]
    fn a_string_is_in_tune_once_it_stays_there() {
        let mut needle = Needle::default();
        play(&mut needle, 39.8, 0.3);
        assert_eq!(needle.advice(), Some(Advice::Up));
        assert!((needle.cents + 20.0).abs() < 0.5);
        // Passing by is not enough.
        play(&mut needle, 40.0, 0.1);
        assert_eq!(needle.advice(), Some(Advice::Up));
        play(&mut needle, 40.2, 0.3);
        assert_eq!(needle.advice(), Some(Advice::Down));
        assert!(needle.green < 0.01);
        play(&mut needle, 40.01, 0.8);
        assert_eq!(needle.advice(), Some(Advice::InTune));
        assert!(needle.green > 0.99);
        // Not quite right is good enough now, but a slipping peg is not.
        play(&mut needle, 40.025, 0.5);
        assert_eq!(needle.advice(), Some(Advice::InTune));
        play(&mut needle, 40.05, 0.1);
        assert_eq!(needle.advice(), Some(Advice::Down));
    }

    #[test]
    fn a_note_that_fades_out_does_not_flicker() {
        let mut needle = Needle::default();
        play(&mut needle, 57.0, 1.0);
        // Heard on and off.
        for _ in 0..10 {
            for _ in 0..20 {
                needle.update(None, FRAME);
                assert!(needle.glow > 0.99 && needle.green > 0.99);
            }
            play(&mut needle, 57.0, 0.02);
        }
        // It stays green until it is dark.
        let mut glow = needle.glow;
        while needle.is_lit() {
            assert_eq!(needle.advice(), Some(Advice::InTune));
            needle.update(None, FRAME);
            assert!(needle.glow <= glow);
            glow = needle.glow;
        }
        assert_eq!(needle.advice(), None);
    }

    #[test]
    fn the_needle_does_not_flicker_between_notes() {
        let mut needle = Needle::default();
        play(&mut needle, 57.45, 0.3);
        play(&mut needle, 57.55, 0.3);
        assert_eq!(needle.note, Some(57));
        play(&mut needle, 57.7, 0.3);
        assert_eq!(needle.note, Some(58));
        assert!((needle.cents + 30.0).abs() < 1.0);
    }
}
