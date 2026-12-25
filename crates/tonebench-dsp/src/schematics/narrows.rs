//! Mild overdrive after the DOD Overdrive Preamp 250 of 1977.
//!
//! The same plan as Sandstone's, but the grey one of 1977 has a tenth of its gain at
//! most, keeps the bass, and clips with two silicon diodes: more a preamp with an
//! edge than a distortion.
//!
//! Source: the schematic and the parts list of the "'77 gray version" by General
//! Guitar Gadgets
//! (<https://generalguitargadgets.com/effects-projects/distortion/dod-overdrive-250/>,
//! read in December 2026). The parts that they mark as optional are left out, and
//! the bias, which filters out all that could reach it, is a fixed voltage.

use super::{SILICON, UA741};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [knob("gain", "Gain", 7.0), knob("level", "Level", 6.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "narrows",
    name: "Narrows",
    kind: Kind::Overdrive,
    about: "A preamp that starts out clean and full and ends in an open crunch. Great with \
            single coils, or in front of an amp on the edge.",
    inspired_by: Some("DOD Overdrive Preamp 250 (1977)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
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
            output: 4,
        },
    ],
    gain: 3.643,
};

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let gain = 500e3 * audio(10.0 - knobs[0]);
    parts.extend([Input(1), Supply(2, 4.5)]);
    parts.extend([
        C(1, 0, 2.2e-9),
        C(1, 3, 10e-9),
        R(3, 4, 10e3),
        R(4, 2, 470e3),
    ]);
    parts.extend([UA741.part(4, 6, 5), R(5, 6, 1e6)]);
    parts.extend([C(6, 7, 47e-9), R(7, 0, 47e3 + gain)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 22e-6), R(2, 3, 10e3), C(3, 0, 2.2e-9)]);
    parts.extend(SILICON.pair(3, 0));
    parts.extend(pot(3, 4, 0, 100e3, audio(knobs[1])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain;
    use super::*;

    /// 1 + 1M / 547k to 1 + 1M / 47k.
    #[test]
    fn the_amplifier_has_the_gain_of_its_resistors() {
        let stage = &SCHEMATIC.stages[0];
        let [low, high] = [0.0, 10.0].map(|knob| gain(stage, &[knob, 5.0], 1000.0));
        assert!((low - 9.0).abs() < 0.3, "{low}");
        assert!((high - 26.9).abs() < 0.3, "{high}");
    }
}
