//! Overdrive after the first Marshall Bluesbreaker of 1991.
//!
//! The gain pot feeds one op-amp back and, with what is left of it, sets how much
//! the second one amplifies. Two pairs of diodes in the second one's feedback clip
//! softly, because 6.8 kilohms in series with them let the peaks through.
//!
//! Sources, read in December 2026: the schematic of the original black pedal at
//! General Guitar Gadgets
//! (<https://generalguitargadgets.com/effects-projects/distortion/bluesbreaker/>),
//! with its values for early units (27 k, 33 k and 10 pF), which the documentation of
//! Aion FX's Cerulean confirms to be those of 1991, except for 47 pF
//! (<https://aionfx.com/app/files/docs/cerulean_documentation.pdf>). The bias is a
//! fixed voltage here, and the footswitch is left out.

use super::{SILICON, TL072};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("gain", "Gain", 6.0),
    knob("tone", "Tone", 5.0),
    knob("volume", "Volume", 7.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "branchline",
    name: "Branchline",
    kind: Kind::Overdrive,
    about: "A gentle, open breakup that keeps the character of guitar and amp. \
            Good for warm rhythm playing and for pushing an amp a little.",
    inspired_by: Some("Marshall Bluesbreaker (1991)"),
    params: &PARAMS,
    // Its diodes clip what the first op-amp has already clipped.
    create: |rate| live::play_finely(&SCHEMATIC, rate, &[1, 1]),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: input,
            output: 5,
        },
        Stage {
            parts: clipper,
            output: 7,
        },
        Stage {
            parts: tone,
            output: 7,
        },
    ],
    gain: 2.529,
};

const GAIN: f64 = 100e3;

fn input(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 10e-9), R(3, 2, 1e6)]);
    parts.push(TL072.part(3, 4, 5));
    parts.extend([R(4, 5, 1.0 + GAIN * knobs[0] / 10.0), C(4, 5, 10e-12)]);
    parts.extend([R(4, 6, 27e3), C(6, 0, 10e-9)]);
    parts.extend([R(4, 7, 33e3), C(7, 6, 10e-9)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5)]);
    parts.push(R(1, 3, 1.0 + GAIN * (1.0 - knobs[0] / 10.0)));
    parts.extend([C(3, 4, 220e-9), R(4, 5, 4.7e3)]);
    parts.extend([C(5, 8, 220e-9), R(8, 6, 4.7e3)]);
    parts.extend([TL072.part(2, 6, 7), R(6, 7, 220e3), R(6, 9, 6.8e3)]);
    parts.extend(SILICON.twice().pair(9, 7));
}

fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 1e3)]);
    parts.extend(pot(3, 4, 5, 25e3, knobs[1] / 10.0));
    parts.extend([C(5, 2, 10e-9), R(4, 6, 6.8e3), C(6, 2, 10e-9)]);
    parts.extend(pot(6, 8, 2, 100e3, audio(knobs[2])));
    parts.extend([C(8, 7, 100e-9), R(7, 0, 1.5e6)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain_within, worst_alias};
    use super::*;

    /// What the resistors and capacitors of the schematic make with perfect op-amps.
    #[test]
    fn the_gain_pot_works_on_both_op_amps() {
        // Bass passes the first one unchanged.
        assert!(gain_within(&SCHEMATIC, 0, &[10.0, 5.0, 5.0], 50.0).abs() < 1.0);
        // 27 k and 33 k side by side at the top: 1 + 100 / 14.85.
        let top = gain_within(&SCHEMATIC, 0, &[10.0, 5.0, 5.0], 8000.0);
        assert!((top - 17.8).abs() < 0.4, "{top}");
        // 220 k over 9.4 k, and over 109.4 k with the pot turned down.
        let loud = gain_within(&SCHEMATIC, 1, &[10.0, 5.0, 5.0], 1000.0);
        let soft = gain_within(&SCHEMATIC, 1, &[0.0, 5.0, 5.0], 1000.0);
        assert!((loud - 27.4).abs() < 0.3, "{loud}");
        assert!((soft - 6.1).abs() < 0.3, "{soft}");
    }

    #[test]
    fn high_notes_do_not_alias() {
        for gain in [6.0, 10.0] {
            let level = worst_alias("branchline", &[("gain", gain)]);
            assert!(level < -65.0, "{level} dB at gain {gain}");
        }
    }
}
