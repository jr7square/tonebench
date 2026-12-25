//! High-gain distortion after the Boss HM-2 Heavy Metal.
//!
//! Two transistor stages of both polarities, then an op-amp with uneven clipping
//! diodes, then a pair of germanium diodes that lets nothing small through and a pair
//! of silicon ones that cuts all else flat. What makes the sound is the equalizer
//! behind them, with one resonance in the bass and two close together in the upper
//! mids, each of which the Color Mix knobs raise by up to 20 dB.
//!
//! Source: the maker's circuit diagram, as shown with the Electric Druid analysis of a
//! pedal that has the same circuit
//! (<https://electricdruid.net/?p=3978>, read in December 2026). That article also
//! tells which diodes are germanium, and the gains the tests check.
//!
//! Left out are the buffers and the electronic switch, whose gain is one, and what
//! filters the supply. Not in the diagram, and so assumed: transistor gains of 300, and
//! that the Dist pot's D taper is an audio one and the tone pots' G taper linear.

use super::{GERMANIUM, Gyrator, M5218, SILICON, transistor};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Diode, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 4] = [
    knob("level", "Level", 5.0),
    knob("low", "Low", 7.0),
    knob("high", "High", 7.0),
    knob("dist", "Dist", 8.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "turbine",
    name: "Turbine",
    kind: Kind::Distortion,
    about: "A roaring wall of distortion with a buzzing, saw-toothed edge. Turn everything \
            up for old-school Swedish metal.",
    inspired_by: Some("Boss HM-2 Heavy Metal (1983)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: transistors,
            output: 12,
        },
        Stage {
            parts: amplifier,
            output: 3,
        },
        Stage {
            parts: clipper,
            output: 6,
        },
        Stage {
            parts: equalizer,
            output: 7,
        },
    ],
    gain: 8.731,
};

/// The pot's wiper is grounded: one end loads the first transistor, the other is the
/// op-amp's gain.
const DIST: f64 = 250e3;

fn transistors(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), R(2, 7, 1e3), C(7, 0, 47e-6)]);
    parts.extend([C(1, 3, 47e-9), R(3, 4, 22e3), R(4, 0, 100e3)]);
    parts.extend([transistor([5, 4, 6], 300.0, false), R(6, 0, 22.0)]);
    parts.extend([R(7, 5, 10e3), R(4, 5, 470e3), C(4, 5, 100e-12)]);
    let load = (DIST * audio(knobs[3])).max(1.0);
    parts.extend([R(5, 8, 150.0), C(8, 9, 10e-6), R(9, 0, load)]);
    parts.extend([C(5, 10, 47e-9), R(10, 11, 22e3), R(11, 7, 100e3)]);
    parts.extend([transistor([12, 11, 13], 300.0, true), R(13, 7, 120.0)]);
    parts.extend([R(11, 12, 470e3), C(11, 12, 100e-12)]);
    parts.extend([R(12, 0, 10e3), R(2, 12, 68e3)]);
}

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let dist = DIST * (1.0 - audio(knobs[3]));
    parts.extend([Input(1), M5218.part(1, 2, 3)]);
    parts.extend([R(2, 3, 220e3), C(2, 3, 100e-12), SILICON.part(2, 3)]);
    // Two in a row are like one with twice the voltage.
    parts.push(Diode {
        from: 3,
        to: 2,
        saturation: SILICON.0,
        ideality: 2.0 * SILICON.1,
    });
    parts.extend([C(2, 4, 47e-9), R(4, 0, 47e3 + dist)]);
}

fn clipper(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(7, 4.5), C(1, 2, 1e-6), R(2, 3, 10e3)]);
    parts.extend(GERMANIUM.pair(3, 4));
    parts.push(R(4, 5, 10e3));
    parts.extend(SILICON.pair(5, 0));
    parts.extend([C(5, 0, 1e-9), C(5, 6, 1e-6), R(6, 7, 68e3)]);
}

fn equalizer(knobs: &[f64], parts: &mut Vec<Part>) {
    let gyrator = |node, next| Gyrator {
        node,
        next,
        reference: 2,
        chip: M5218,
    };
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 3.3e3), M5218.part(3, 4, 5)]);
    parts.extend([R(4, 5, 3.3e3), C(4, 5, 470e-12)]);
    parts.extend(pot(4, 8, 3, 10e3, knobs[1] / 10.0));
    parts.extend(gyrator(8, 10).parts(1.5e-6, 330.0, 68e-9, 100e3));
    parts.extend(pot(4, 9, 3, 10e3, knobs[2] / 10.0));
    parts.extend(gyrator(9, 13).parts(150e-9, 330.0, 6.8e-9, 82e3));
    parts.extend(gyrator(9, 16).parts(100e-9, 330.0, 4.7e-9, 100e3));
    parts.extend([C(5, 6, 10e-6), R(6, 19, 10e3)]);
    parts.extend(pot(19, 7, 0, 10e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, gain_around};
    use super::*;

    /// 24 and 21 dB for the transistors, 15 dB for the op-amp.
    #[test]
    fn the_stages_have_the_published_gain() {
        let [first, second, ..] = SCHEMATIC.stages else {
            panic!("too few stages")
        };
        let transistors = gain(first, &[5.0; 4], 1000.0);
        assert!((41.0..46.0).contains(&transistors), "{transistors}");
        let loudest = gain_around(second, &[5.0, 5.0, 5.0, 10.0], 4.5, 1000.0);
        assert!((loudest - 15.0).abs() < 0.5, "{loudest}");
    }

    /// What the parts of the three resonances give for their frequencies.
    #[test]
    fn the_color_mix_raises_three_bands() {
        let equalizer = &SCHEMATIC.stages[3];
        let at = |low, high, hz| gain_around(equalizer, &[10.0, low, high, 5.0], 4.5, hz);
        // The level pot loads the output by half.
        let raised = |low, high, hz| at(low, high, hz) + 6.0;
        assert!((raised(5.0, 5.0, 1000.0)).abs() < 0.3);
        assert!((18.0..21.0).contains(&raised(10.0, 5.0, 87.0)));
        for hz in [960.0, 1278.0] {
            assert!((20.0..23.0).contains(&raised(5.0, 10.0, hz)), "{hz}");
        }
    }
}
