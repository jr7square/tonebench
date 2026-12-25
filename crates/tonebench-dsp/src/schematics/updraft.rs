//! Clean boost after the MXR Micro Amp of the late 1970s.
//!
//! One op-amp with up to 27 dB of gain and nothing else, until it reaches the ends
//! of its supply.
//!
//! Source: the schematic by General Guitar Gadgets
//! (<https://generalguitargadgets.com/pdf/ggg_mamp_sc.pdf>, read in December 2026),
//! with the 50 pF and the 1N270 it names as the original parts. The diode is taken
//! as 0.2 V less supply, and the bias, which filters out all that could reach it, is
//! a fixed voltage. Bandwidth and slew rate are those of the TL061's data sheet
//! (<https://www.ti.com/lit/ds/symlink/tl061.pdf>); it is assumed to reach within
//! 1.5 V of either end.

use super::Chip;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("gain", "Gain", 5.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "updraft",
    name: "Updraft",
    kind: Kind::Boost,
    about: "Pure, even gain with nothing taken away. Lifts a solo above the band, or drives \
            the front of an amp without changing its voice.",
    inspired_by: Some("MXR Micro Amp (1978)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: amplifier,
        output: 9,
    }],
    gain: 0.508,
};

const TL061: Chip = Chip {
    bandwidth: 1e6,
    slew: 3.5e6,
    reach: [1.5, 7.3],
};

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let gain = 500e3 * audio(10.0 - knobs[0]);
    parts.extend([Input(1), Supply(3, 4.4)]);
    parts.extend([C(1, 2, 100e-9), R(2, 3, 10e6), R(2, 4, 1e3)]);
    parts.extend([TL061.part(4, 5, 6), R(5, 6, 56e3), C(5, 6, 50e-12)]);
    parts.extend([R(5, 7, gain + 2.7e3), C(7, 0, 4.7e-6)]);
    parts.extend([C(6, 8, 15e-6), R(8, 9, 470.0), R(9, 0, 10e3)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain;
    use super::*;

    /// 1 + 56k / (2.7k + 500k) to 1 + 56k / 2.7k, less what 470 ohms take away.
    #[test]
    fn it_goes_from_unity_to_26_decibels() {
        let stage = &SCHEMATIC.stages[0];
        let [low, high] = [0.0, 10.0].map(|knob| gain(stage, &[knob], 1000.0));
        assert!((low - 0.5).abs() < 0.2, "{low}");
        assert!((high - 26.3).abs() < 0.3, "{high}");
    }
}
