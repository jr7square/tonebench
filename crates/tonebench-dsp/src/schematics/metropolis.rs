//! High-gain distortion after the Boss MT-2 Metal Zone.
//!
//! A hump at 1 kHz goes into an op-amp that amplifies up to 252 times and two diodes
//! against ground. Two resonances at 105 Hz and 4.9 kHz then turn the hump into a
//! scoop, and an equalizer with a sweepable middle takes it anywhere from there.
//!
//! Source: the maker's service notes of April 1991 and the Electric Druid analysis that
//! shows them (<https://electricdruid.net/boss-mt-2-metal-zone-pedal-analysis/>, read in
//! December 2026).
//!
//! Left out are the buffers and the electronic switch, whose gain is one, and an
//! inverter that only turns the signal around, for which `gain` is negative. Assumed
//! are transistor gains of 300, and that the tone pots' G taper is linear.

use super::{Chip, Gyrator, M5218, SILICON};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::{
    Node,
    Part::{self, Capacitor as C, Input, Resistor as R, Supply},
};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 6] = [
    knob("level", "Level", 5.0),
    knob("high", "High", 5.0),
    knob("low", "Low", 6.0),
    knob("middle", "Middle", 4.0),
    knob("mid_freq", "Mid Freq", 4.0),
    knob("dist", "Dist", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "metropolis",
    name: "Metropolis",
    kind: Kind::Distortion,
    about: "Dense, endlessly sustaining high gain with a powerful equalizer. The sweepable \
            middle goes from a hollow scoop to a singing lead.",
    inspired_by: Some("Boss MT-2 Metal Zone (1991)"),
    params: &PARAMS,
    create: |rate| live::play_finely(&SCHEMATIC, rate, &[2]),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: hump,
            output: 6,
        },
        Stage {
            parts: amplifier,
            output: 6,
        },
        Stage {
            parts: clipper,
            output: 7,
        },
        Stage {
            parts: scoop,
            output: 5,
        },
        Stage {
            parts: shelves,
            output: 5,
        },
        Stage {
            parts: middle,
            output: 15,
        },
    ],
    gain: -4.4,
};

/// A gyrator with a transistor that follows its base instead of an op-amp. Biased at
/// 0.38 mA, it is taken as a fast amplifier of one with the 68 ohms in series that its
/// emitter has, for which there is a test. Node 3 is half the supply, and it takes four
/// nodes from `next` on.
fn ring(node: Node, next: Node, [outer, inner]: [f64; 2], [series, shunt]: [f64; 2]) -> [Part; 7] {
    const FOLLOWER: Chip = Chip {
        bandwidth: 50e6,
        slew: 100e6,
        reach: [0.7, 9.0],
    };
    let [a, b, emitter, out] = [next, next + 1, next + 2, next + 3];
    [
        C(node, a, outer),
        R(a, emitter, series),
        C(a, b, inner),
        R(b, 3, shunt),
        FOLLOWER.part(b, out, out),
        R(out, emitter, 68.0),
        R(emitter, 0, 10e3),
    ]
}

fn hump(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(3, 4.5)]);
    parts.extend([C(1, 4, 15e-9), R(4, 3, 100e3), M5218.part(4, 5, 6)]);
    parts.extend([R(5, 6, 220e3), C(5, 6, 100e-12)]);
    parts.extend(ring(5, 7, [27e-9, 10e-9], [2.2e3, 47e3]));
}

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let dist = 250e3 * audio(knobs[5]);
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 10e3), R(3, 2, 10e3)]);
    parts.extend([C(3, 2, 47e-9), C(3, 4, 33e-9), R(4, 2, 100e3)]);
    parts.extend([M5218.part(4, 5, 6), R(5, 6, 1e3 + dist), C(5, 6, 47e-12)]);
    parts.extend([R(5, 7, 1e3), C(7, 0, 10e-6)]);
}

fn clipper(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 10e-6), R(3, 4, 2.2e3)]);
    parts.extend(SILICON.pair(4, 0));
    parts.extend([R(4, 5, 10e3), R(5, 6, 4.7e3), C(6, 0, 15e-9)]);
    parts.extend([C(5, 7, 1e-6), R(7, 2, 100e3)]);
}

fn scoop(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(3, 4.5)]);
    parts.extend([M5218.part(1, 4, 5), R(4, 5, 3.3e3), C(4, 5, 47e-12)]);
    parts.extend(ring(4, 6, [15e-9, 1.5e-9], [1e3, 47e3]));
    parts.extend(ring(4, 10, [220e-9, 47e-9], [470.0, 470e3]));
}

fn shelves(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 22e3), M5218.part(3, 4, 5)]);
    parts.extend([R(4, 5, 22e3), C(4, 5, 10e-12)]);
    parts.extend(pot(4, 6, 3, 100e3, knobs[1] / 10.0));
    parts.extend([R(6, 7, 2.2e3), C(7, 0, 10e-9)]);
    parts.extend(pot(4, 8, 3, 100e3, knobs[2] / 10.0));
    let low = Gyrator {
        node: 8,
        next: 9,
        reference: 2,
        chip: M5218,
    };
    parts.extend(low.parts(220e-9, 2.2e3, 47e-9, 100e3));
}

/// A bridge of two resistors and two capacitors that the Mid Freq knob moves, between
/// a mix of what goes in and what comes out and the op-amp's other input.
fn middle(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 1e-6), R(3, 4, 47e3)]);
    parts.extend([M5218.part(5, 4, 6), R(4, 6, 47e3), C(4, 6, 100e-12)]);
    parts.extend([R(5, 2, 1e6), C(5, 7, 100e-9)]);
    parts.extend([R(3, 8, 330.0), C(6, 9, 1e-6), R(9, 10, 330.0)]);
    parts.extend(pot(10, 11, 8, 100e3, knobs[3] / 10.0));
    let frequency = 50e3 * audio(10.0 - knobs[4]);
    parts.extend([M5218.part(11, 12, 12), C(12, 13, 22e-9)]);
    parts.extend([R(13, 7, 2.2e3 + frequency), R(7, 0, 2.2e3 + frequency)]);
    parts.extend([C(7, 0, 8.2e-9), C(6, 14, 10e-6)]);
    parts.extend(pot(14, 15, 0, 50e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, gain_around};
    use super::super::transistor;
    use super::*;

    /// With the middle at `middle` and `mid_freq`, and everything else half way up.
    fn at(stage: usize, [middle, mid_freq]: [f64; 2], hz: f32) -> f32 {
        let values = [10.0, 5.0, 5.0, middle, mid_freq, 5.0];
        gain_around(&SCHEMATIC.stages[stage], &values, 4.5, hz)
    }

    #[test]
    fn a_hump_goes_in_and_a_scoop_comes_out() {
        let [low, top, high] =
            [200.0, 1000.0, 5000.0].map(|hz| gain(&SCHEMATIC.stages[0], &[5.0; 6], hz));
        assert!(top > low + 15.0 && top > high + 15.0, "{low} {top} {high}");
        let [bass, middle, treble] = [105.0, 500.0, 4898.0].map(|hz| at(3, [5.0; 2], hz));
        assert!(bass > middle + 5.0 && treble > middle + 9.0);
    }

    /// 15 dB either way, from 240 Hz to 4.7 kHz, or 6.3 kHz when it cuts.
    #[test]
    fn the_middle_sweeps_as_published() {
        for (middle, mid_freq, hz, expected) in [
            (10.0, 0.0, 240.0, 15.0),
            (10.0, 10.0, 4700.0, 15.0),
            (0.0, 0.0, 240.0, -15.0),
            (0.0, 10.0, 6300.0, -15.0),
        ] {
            let level = at(5, [middle, mid_freq], hz);
            assert!((level - expected).abs() < 1.1, "{hz} Hz: {level} dB");
        }
        assert!(at(5, [5.0, 5.0], 1000.0).abs() < 0.3);
    }

    /// The hump with the transistor itself, from a whisper to a hard strum.
    #[test]
    fn the_transistor_is_as_good_as_linear() {
        let levels = |parts: fn(&[f64], &mut Vec<Part>)| {
            let stage = Stage { parts, output: 6 };
            [300.0, 1000.0, 3000.0].map(|hz| gain(&stage, &[5.0; 6], hz))
        };
        let real = levels(|_, parts| {
            hump(&[], parts);
            parts.truncate(parts.len() - 7);
            let [a, b, emitter] = [7, 8, 9];
            parts.extend([C(5, a, 27e-9), R(a, emitter, 2.2e3), C(a, b, 10e-9)]);
            parts.extend([R(b, 3, 47e3), Supply(2, 9.0), R(emitter, 0, 10e3)]);
            parts.push(transistor([2, b, emitter], 300.0, false));
        });
        for (ours, real) in levels(hump).iter().zip(real) {
            assert!((ours - real).abs() < 0.4, "{ours} dB for {real} dB");
        }
    }
}
