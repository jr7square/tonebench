//! Hard-clipping distortion after the MXR Distortion+ of the late 1970s.
//!
//! One slow op-amp amplifies up to 213 times, less so below 720 Hz, and two
//! germanium diodes clip what comes out of it against ground.
//!
//! Source: the ElectroSmash analysis of the MXR Distortion+
//! (<https://www.electrosmash.com/posts/mxr-distortion-plus-analysis/>, read in
//! December 2026). The bias, which filters out all that could reach it, is a fixed
//! voltage here. The pot has the reversed taper of the original.

use super::{GERMANIUM, UA741};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("distortion", "Distortion", 6.0),
    knob("output", "Output", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "sandstone",
    name: "Sandstone",
    kind: Kind::Distortion,
    about: "Two knobs and a soft germanium crunch, slightly fuzzy when turned up. \
            Great for pushing an amp that is already breaking up.",
    inspired_by: Some("MXR Distortion+ (1978)"),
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
    gain: 7.2,
};

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let distortion = 1e6 * audio(10.0 - knobs[0]);
    parts.extend([Input(1), Supply(2, 4.5)]);
    parts.extend([C(1, 0, 1e-9), C(1, 3, 10e-9), R(3, 4, 10e3), R(4, 2, 1e6)]);
    parts.extend([UA741.part(4, 6, 5), R(5, 6, 1e6)]);
    parts.extend([C(6, 7, 47e-9), R(7, 0, 4.7e3 + distortion)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 1e-6), R(2, 3, 10e3), C(3, 0, 1e-9)]);
    parts.extend(GERMANIUM.pair(3, 0));
    parts.extend(pot(3, 4, 0, 10e3, audio(knobs[1])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain;
    use super::*;

    /// Up to 46.5 dB for a perfect op-amp, of which this one's bandwidth takes some,
    /// and up to 3 dB less at 720 Hz, where its phase makes up for a part.
    #[test]
    fn the_amplifier_has_the_published_gain() {
        let stage = &SCHEMATIC.stages[0];
        assert!((gain(stage, &[0.0, 5.0], 1000.0) - 6.0).abs() < 0.3);
        let [high, low] = [2000.0, 720.0].map(|hz| gain(stage, &[10.0, 5.0], hz));
        assert!((44.0..46.5).contains(&high), "{high}");
        assert!((43.5..44.5).contains(&low), "{low}");
    }
}
