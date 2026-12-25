//! Overdrive after the Boss OD-1 of 1977.
//!
//! An op-amp with one diode one way and two the other, so that the two halves of the
//! wave are rounded differently, and a filter behind it that darkens what comes out.
//!
//! Sources: the factory schematic, ET-23D, and the notes on it by Electric Druid
//! (<https://electricdruid.net/designing-a-classic-overdrive/> and
//! <https://electricdruid.net/images/overdrive/BossOD-1Overdrive.gif>, read in
//! December 2026), which also say that the diodes are like the 1N4148. The op-amp is
//! taken for a 4558 and the current gain of the transistor as 250, neither of which the
//! schematic gives. The switching is left out, and so is the second follower, which
//! only passes on what the level control leaves.

use super::{RC4558, SILICON, npn};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("over_drive", "Over Drive", 6.0),
    knob("level", "Level", 4.25),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "breaker",
    name: "Breaker",
    kind: Kind::Overdrive,
    about: "Warm overdrive that clips each half of the wave differently. Smooth on top and \
            tight below, with the feel of a small amp turned up.",
    inspired_by: Some("Boss OD-1 Over Drive (1977)"),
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
            parts: filter,
            output: 9,
        },
    ],
    gain: 1.363,
};

fn input(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), Supply(3, 4.5)]);
    parts.extend([R(1, 4, 1e3), C(4, 5, 47e-9), R(5, 3, 470e3)]);
    parts.extend([npn([2, 5, 6], 250.0), R(6, 0, 10e3)]);
    parts.extend([C(6, 7, 4.7e-9), R(7, 3, 100e3)]);
}

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), RC4558.part(1, 3, 4)]);
    parts.extend([R(3, 5, 4.7e3), C(5, 2, 47e-9)]);
    parts.push(R(3, 4, 33e3 + 100e3 * knobs[0]));
    parts.extend([SILICON.part(3, 4), SILICON.twice().part(4, 3)]);
}

/// The filter and the level control.
fn filter(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(2, 5, 10e3)]);
    parts.extend([R(1, 3, 10e3), RC4558.part(5, 3, 4)]);
    parts.extend([R(3, 4, 10e3), C(3, 4, 18e-9)]);
    parts.extend([C(4, 6, 1e-6), R(6, 7, 4.7e3)]);
    parts.extend(pot(7, 8, 2, 10e3, knobs[1] / 10.0));
    parts.extend([C(8, 9, 47e-9), R(9, 0, 1e6)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_around;
    use super::*;

    /// 18 and 46.8 dB far above the corner at 720 Hz.
    #[test]
    fn the_amplifier_has_the_published_gain() {
        let stage = &SCHEMATIC.stages[1];
        let [low, high] = [0.0, 10.0].map(|knob| gain_around(4.5, stage, &[knob, 5.0], 5000.0));
        assert!((low - 18.0).abs() < 0.5, "{low}");
        assert!((high - 46.8).abs() < 1.5, "{high}");
    }

    #[test]
    fn the_filter_has_the_published_corner() {
        let filter = Stage {
            output: 4,
            ..SCHEMATIC.stages[2]
        };
        let [low, corner] = [50.0, 884.0].map(|hz| gain_around(4.5, &filter, &[5.0; 2], hz));
        assert!(low.abs() < 0.1, "{low}");
        assert!((low - corner - 3.0).abs() < 0.2, "{corner}");
    }
}
