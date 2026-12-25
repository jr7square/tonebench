//! Overdrive after the Boss SD-1 of 1981.
//!
//! Breaker's clipping amplifier with more bass going in, and a tone control behind
//! it that cuts or lifts the treble.
//!
//! Sources: the factory schematic and the notes on it by Electric Druid
//! (<https://electricdruid.net/designing-a-classic-overdrive/> and
//! <https://electricdruid.net/images/overdrive/BossSD-1SuperOverdrive.gif>, read in
//! December 2026), which also say that the diodes are like the 1N4148. Where the two
//! differ, at the tone control, this follows the factory. The op-amp is taken for a
//! 4558 and the current gain of the transistor as 250, neither of which the
//! schematic gives. The curve of the tone pot, a "W" taper, is taken as a smooth S.
//! The switching is left out, and so is the second follower, which only passes on
//! what the level control leaves.

use super::{RC4558, SILICON, npn};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("level", "Level", 6.0),
    knob("tone", "Tone", 5.0),
    knob("drive", "Drive", 5.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "clipper",
    name: "Clipper",
    kind: Kind::Overdrive,
    about: "Uneven clipping with a strong middle and a tone control that reaches from mellow \
            to biting. A classic for tightening a high-gain amp.",
    inspired_by: Some("Boss SD-1 Super Over Drive (1981)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: input,
            output: 7,
        },
        Stage {
            parts: clipper,
            output: 4,
        },
        Stage {
            parts: tone,
            output: 12,
        },
    ],
    gain: 1.209,
};

fn input(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), Supply(3, 4.5)]);
    parts.extend([R(1, 4, 10e3), C(4, 5, 47e-9), R(5, 3, 470e3)]);
    parts.extend([npn([2, 5, 6], 250.0), R(6, 0, 10e3)]);
    parts.extend([C(6, 7, 18e-9), R(7, 3, 100e3)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), RC4558.part(1, 3, 4)]);
    parts.extend([R(3, 5, 4.7e3), C(5, 2, 47e-9)]);
    parts.push(R(3, 4, 33e3 + 100e3 * knobs[2]));
    parts.extend([SILICON.part(3, 4), SILICON.twice().part(4, 3)]);
}

/// The tone and level controls.
fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    let turn = knobs[1] / 10.0;
    let travel = turn * turn * (3.0 - 2.0 * turn);
    parts.extend([Input(1), Supply(3, 4.5)]);
    parts.extend([R(1, 2, 10e3), C(2, 3, 18e-9), RC4558.part(2, 4, 5)]);
    parts.extend([R(4, 5, 10e3), C(4, 5, 10e-9)]);
    parts.extend(pot(4, 6, 2, 20e3, travel));
    parts.extend([C(6, 7, 27e-9), R(7, 0, 470.0)]);
    parts.extend([C(5, 8, 1e-6), R(8, 9, 4.7e3)]);
    parts.extend(pot(9, 10, 3, 10e3, knobs[0] / 10.0));
    parts.extend([R(10, 11, 22e3), C(11, 12, 47e-9), R(12, 0, 1e6)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_around;
    use super::*;

    /// 18 and 46.8 dB far above the corner at 720 Hz.
    #[test]
    fn the_amplifier_has_the_published_gain() {
        let stage = &SCHEMATIC.stages[1];
        let [low, high] =
            [0.0, 10.0].map(|knob| gain_around(4.5, stage, &[5.0, 5.0, knob], 5000.0));
        assert!((low - 18.0).abs() < 0.5, "{low}");
        assert!((high - 46.8).abs() < 1.5, "{high}");
    }

    #[test]
    fn the_tone_control_leaves_the_bass_and_turns_the_treble() {
        let stage = &Stage {
            output: 5,
            ..SCHEMATIC.stages[2]
        };
        let at = |knob: f64, hz| gain_around(4.5, stage, &[5.0, knob, 5.0], hz);
        assert!(at(0.0, 50.0).abs() < 0.3 && at(10.0, 50.0).abs() < 0.3);
        let [dark, even, bright] = [0.0, 5.0, 10.0].map(|knob| at(knob, 2000.0));
        assert!(
            dark + 6.0 < even && even + 6.0 < bright,
            "{dark}, {even}, {bright}"
        );
    }
}
