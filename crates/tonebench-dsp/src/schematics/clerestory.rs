//! Overdrive after the Paul Cochrane Timmy of 2004.
//!
//! One op-amp with diodes in its feedback, a bass control before the clipping and a
//! treble control behind it, and a second op-amp that doubles the level. That one runs
//! into the supply when played hard: the first adds the clean input to what the diodes
//! let through, and its designer warns how little room is left.
//!
//! Sources, read in December 2026: the schematic redrawn by Celadine with
//! information from Paul Cochrane, and his own remarks on it
//! (<https://revolutiondeux.blogspot.com/2008/05/wanna-build-timmy-overdrive.html>).
//! The documentation of Aion FX's Termina, which follows a later revision, has the
//! same circuit and gives the tapers of the bass and volume pots
//! (<https://aionfx.com/app/files/docs/termina_documentation.pdf>). Its treble pot is
//! linear, but the pedal drawn here had a logarithmic one: Cochrane changed that years
//! later "to cut back on the dead spot between 7-10 with the audio taper"
//! (<https://manticorefx.wordpress.com/2017/10/26/timmy-versions/>). The switches inside
//! the pedal, which add further diodes, are off. As in the original, both tone controls
//! take away when turned up. The bias is a fixed voltage here.

use super::{JRC4559, SILICON};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 4] = [
    knob("drive", "Drive", 5.0),
    knob("bass_cut", "Bass Cut", 4.0),
    knob("treble_cut", "Treble Cut", 3.0),
    knob("volume", "Volume", 7.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "clerestory",
    name: "Clerestory",
    kind: Kind::Overdrive,
    about: "Clear drive without a hump in the middle, so the guitar stays itself. \
            Bass Cut tightens it, and Treble Cut smooths it.",
    inspired_by: Some("Paul Cochrane Timmy (2004)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: clipper,
            output: 5,
        },
        Stage {
            parts: treble,
            output: 5,
        },
        Stage {
            parts: volume,
            output: 3,
        },
    ],
    gain: 0.48,
};

/// The supply divided by 8.2 and 10 kilohms.
const BIAS: f64 = 4.95;

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS), C(1, 3, 47e-9), R(3, 2, 510e3)]);
    parts.push(JRC4559.part(3, 4, 5));
    // The wiper is joined to one end through 3.3 k, which sets the least gain.
    parts.extend(pot(5, 6, 4, 1e6, 1.0 - audio(knobs[0])));
    parts.extend([R(6, 4, 3.3e3), C(4, 5, 100e-12)]);
    parts.extend(SILICON.twice().pair(4, 5));
    parts.extend([R(4, 7, 3.3e3), C(7, 0, 39e-9)]);
    parts.extend([R(7, 8, 1.0 + 50e3 * audio(knobs[1])), C(8, 0, 1e-6)]);
}

fn treble(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS)]);
    parts.push(R(1, 3, 1.5e3 + 50e3 * audio(knobs[2])));
    parts.extend([C(3, 0, 10e-9), JRC4559.part(3, 4, 5)]);
    parts.extend([R(4, 5, 3.3e3), R(4, 2, 3.3e3)]);
}

fn volume(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 1e-6)]);
    parts.extend(pot(2, 3, 0, 10e3, audio(knobs[3])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;

    /// "That 1st stage swings from a gain of 2 up to about [...] 304", and the second
    /// one has 6 dB.
    #[test]
    fn the_gain_is_what_its_designer_says() {
        let least = gain_within(&SCHEMATIC, 0, &[0.0, 0.0, 0.0, 5.0], 1000.0);
        assert!((least - 6.0).abs() < 0.3, "{least}");
        // 100 pF take off the top of the greatest gain above 1.6 kHz.
        let most = gain_within(&SCHEMATIC, 0, &[10.0, 0.0, 0.0, 5.0], 300.0);
        assert!((most - 49.4).abs() < 0.7, "{most}");
        let makeup = gain_within(&SCHEMATIC, 1, &[0.0, 0.0, 0.0, 5.0], 1000.0);
        assert!((makeup - 6.0).abs() < 0.2, "{makeup}");
    }

    #[test]
    fn the_tone_controls_cut() {
        let bass = |cut| gain_within(&SCHEMATIC, 0, &[7.0, cut, 0.0, 5.0], 100.0);
        assert!(bass(0.0) - bass(10.0) > 12.0);
        let treble = |cut| gain_within(&SCHEMATIC, 1, &[7.0, 0.0, cut, 5.0], 3000.0);
        assert!(treble(0.0) - treble(10.0) > 12.0);
    }

    /// Known for leaving the guitar as it is: before the diodes set in, that is.
    #[test]
    fn it_is_open_by_default() {
        let values: Vec<f64> = PARAMS.iter().map(|p| f64::from(p.default)).collect();
        let at = |hz| [0, 1].map(|stage| gain_within(&SCHEMATIC, stage, &values, hz));
        let level = |hz| at(hz).iter().sum::<f32>();
        let middle = level(850.0);
        for hz in [100.0, 200.0, 400.0, 2000.0, 4300.0, 6000.0] {
            let change = level(hz) - middle;
            assert!(change.abs() < 2.5, "{change} dB at {hz} Hz");
        }
    }
}
