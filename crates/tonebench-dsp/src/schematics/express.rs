//! Distortion after the Marshall Guv'nor of 1988.
//!
//! Two op-amps amplify up to about 3000 times, two red light-emitting diodes clip
//! the result against ground, and a passive tone stack like that of a big valve amp
//! follows.
//!
//! Source: the ElectroSmash analysis of the Marshall Guv'nor
//! (<https://www.electrosmash.com/posts/marshall-guvnor-analysis/>, read in December
//! 2026). It gives the diodes 1.8 to 2 V; their curve is assumed to have an ideality
//! factor of two, as is usual for red ones. The tapers of the pots are not published:
//! level and middle are assumed to be logarithmic, middle because its upper half would
//! do next to nothing otherwise, and all others linear. The bias is a fixed
//! voltage here, and footswitch and effects loop are left out.

use super::{Junction, TL072};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 5] = [
    knob("gain", "Gain", 5.0),
    knob("bass", "Bass", 5.0),
    knob("middle", "Middle", 8.0),
    knob("treble", "Treble", 5.0),
    knob("level", "Level", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "express",
    name: "Express",
    kind: Kind::Distortion,
    about: "The roar of a big British stack in a box, with full tone controls. \
            Made for hard rock rhythm and singing leads into a clean amp.",
    inspired_by: Some("Marshall Guv'nor (1988)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: input,
            output: 5,
        },
        Stage {
            parts: amplifier,
            output: 7,
        },
        Stage {
            parts: tone,
            output: 10,
        },
    ],
    gain: 1.696,
};

const GAIN: f64 = 100e3;

/// A red light-emitting diode with 1.8 V at 2 mA.
const RED: Junction = Junction(1.5e-18, 2.0);

fn input(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 9.6e-9), R(3, 2, 1e6)]);
    parts.push(TL072.part(3, 4, 5));
    parts.extend([R(4, 5, 1.0 + GAIN * knobs[0] / 10.0), C(4, 5, 120e-12)]);
    parts.extend([R(4, 6, 2.2e3), C(6, 0, 100e-9)]);
}

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5)]);
    parts.push(R(1, 3, 1.0 + GAIN * (1.0 - knobs[0] / 10.0)));
    parts.extend([C(3, 4, 220e-9), R(4, 5, 10e3), C(5, 6, 100e-9)]);
    parts.extend([TL072.part(2, 6, 7), R(6, 7, 680e3), C(6, 7, 220e-12)]);
}

fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    let [bass, treble] = [1, 3].map(|n| knobs[n] / 10.0);
    parts.extend([Input(1), C(1, 2, 220e-9), R(2, 3, 1e3)]);
    parts.extend(RED.pair(3, 0));
    parts.extend([R(3, 4, 1.5e3), C(3, 5, 4.7e-9), C(5, 6, 10e-9)]);
    parts.push(R(6, 7, 100.0));
    parts.extend(pot(7, 8, 0, 10e3, audio(knobs[2])));
    parts.extend([C(4, 8, 220e-9), R(4, 9, 680.0), C(9, 0, 68e-9)]);
    // Turned up, the wiper is at the grounded end.
    parts.extend(pot(9, 11, 0, 10e3, 1.0 - bass));
    parts.extend([C(4, 11, 100e-9), R(11, 0, 680.0)]);
    parts.extend(pot(5, 12, 9, 10e3, treble));
    parts.extend(pot(12, 13, 0, 100e3, audio(knobs[4])));
    parts.extend([R(13, 10, 22e3), C(10, 0, 470e-12)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;

    #[test]
    fn the_amplifiers_have_the_published_gain() {
        let knobs = [10.0, 5.0, 5.0, 5.0, 5.0];
        // 33.3 dB, less what its two capacitors take off, whose corners are at
        // 723 Hz and 13.2 kHz.
        let first = gain_within(&SCHEMATIC, 0, &knobs, 3000.0);
        assert!((first - 32.8).abs() < 0.4, "{first}");
        // 36.7 dB, less 2.3 dB for the capacitors in front of it and 220 pF.
        let second = gain_within(&SCHEMATIC, 1, &knobs, 300.0);
        assert!((second - 34.3).abs() < 0.4, "{second}");
    }

    #[test]
    fn the_tone_controls_work_on_their_part_of_the_spectrum() {
        for (knob, own, other) in [(1, 80.0, 3000.0), (2, 700.0, 80.0), (3, 5000.0, 80.0)] {
            let change = |hz| {
                let [low, high] = [0.0, 10.0].map(|x| {
                    let mut knobs = [5.0; 5];
                    knobs[knob] = x;
                    gain_within(&SCHEMATIC, 2, &knobs, hz)
                });
                high - low
            };
            let (own, other) = (change(own), change(other));
            assert!(own > 3.0 && own > other.abs() + 2.0, "{knob}: {own} {other}");
        }
    }

    #[test]
    fn the_diodes_hold_the_published_voltage() {
        let current = |v: f64| RED.0 * (v / (RED.1 * crate::part::VT)).exp();
        assert!(current(1.8) > 1e-3 && current(2.0) < 0.1);
    }
}
