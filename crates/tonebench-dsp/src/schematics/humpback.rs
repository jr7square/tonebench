//! Wall of fuzz after the Electro-Harmonix Big Muff Pi of 1978 with op-amps.
//!
//! Two halves of a 4558 boost and round off, a 741 with six silicon diodes clips
//! once instead of twice, and a passive tone control scoops the middle.
//!
//! Source: the schematic, parts list and voltages of madbean's PigButt2019
//! (<https://madbeanpedals.com/projects/_folders/DistBoostOD/pdf/PigButt2019.pdf>,
//! read in December 2026), a copy of that pedal. What it says was added is left
//! out: the capacitor at the output and the switch around the tone control, which
//! belongs to a later version. Three diodes in a row are one with three times the
//! voltage, and bias voltages are fixed.

use super::{RC4558, SILICON, UA741, Junction};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("volume", "Volume", 5.0),
    knob("sustain", "Sustain", 7.0),
    knob("tone", "Tone", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "humpback",
    name: "Humpback",
    kind: Kind::Fuzz,
    about: "A huge, dense wall of fuzz with long sustain, grainier than its \
            transistor sister. Stack chords and let them roar.",
    inspired_by: Some("Electro-Harmonix Op-Amp Big Muff (1978)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: amplifier,
            output: 5,
        },
        Stage {
            parts: clipper,
            output: 11,
        },
        Stage {
            parts: tone,
            output: 6,
        },
    ],
    gain: 3.685,
};

/// Three 1N914 in a row, after the usual model.
const DIODES: Junction = Junction(SILICON.0, 3.0 * SILICON.1);

fn amplifier(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 150e-9), R(3, 4, 56e3)]);
    parts.extend([RC4558.part(2, 4, 5), R(4, 5, 330e3)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    // A low-pass filter with a hump, and a gain of ten.
    parts.extend([Input(1), Supply(12, 9.0 / 1.82)]);
    parts.extend([R(1, 2, 10e3), R(2, 3, 47e3), C(3, 0, 10e-9), C(2, 5, 4.7e-9)]);
    parts.extend([RC4558.part(3, 4, 5), R(4, 5, 560e3), R(4, 7, 62e3)]);
    parts.extend(pot(5, 6, 8, 10e3, knobs[1] / 10.0));
    parts.extend([R(8, 7, 47.0), C(7, 0, 10e-6)]);
    parts.extend([C(6, 9, 1e-6), R(9, 10, 8.2e3)]);
    parts.extend([UA741.part(12, 10, 11), R(10, 11, 470e3), C(10, 11, 150e-12)]);
    parts.extend(DIODES.pair(10, 11));
}

fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 100e-9), R(2, 0, 1.2e3)]);
    parts.extend([C(1, 3, 1e-6), R(3, 4, 5.6e3), C(4, 0, 120e-9)]);
    parts.extend(pot(2, 5, 4, 10e3, knobs[2] / 10.0));
    parts.extend(pot(5, 6, 0, 100e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, resting};
    use super::*;

    #[test]
    fn rests_at_the_published_voltages() {
        let mut parts = Vec::new();
        clipper(&[5.0; 3], &mut parts);
        let circuit = crate::circuit::Circuit::with_input(&parts, 384e3, 4.5);
        for (node, volts) in [(5, 4.59), (10, 4.92), (11, 4.98)] {
            let v = circuit.voltage(node);
            assert!((v - volts).abs() < 0.15, "node {node}: {v} V, not {volts}");
        }
        let first = resting(&SCHEMATIC.stages[0], &[5.0; 3], 4.57);
        assert!((first.voltage(5) - 4.6).abs() < 0.05);
    }

    /// 330 over 56 kohm.
    #[test]
    fn the_first_stage_has_the_gain_of_its_resistors() {
        let level = gain(&SCHEMATIC.stages[0], &[5.0; 3], 1000.0);
        assert!((level - 15.4).abs() < 0.1, "{level}");
    }
}
