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
//! filters the supply. The tone pots have the G taper that Emerald's has too.
//!
//! The values are not the printed ones. They were found by comparing the model with
//! captures of a real pedal, neural networks that state an error of 0.04 to 0.15 %
//! (HM-2 by Peter N, <https://github.com/pelennor2170/NAM_models>). The error on guitar
//! playing that was not used for it went from 14 to 0.8 %. They stand for the
//! tolerances of the parts and for what the diagram leaves out, so a single one of them
//! need not be what that pedal has inside. The captures only cover the first fifth of
//! the Dist knob, but show there that its D taper is an audio one turned around.

use super::{Gyrator, Junction, M5218, transistor};
use crate::drive::{g_taper, knob};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 4] = [
    knob("level", "Level", 3.75),
    knob("low", "Low", 6.0),
    knob("high", "High", 6.0),
    knob("dist", "Dist", 3.0),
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
/// Fitted: what is left of it at the end.
const DIST_END: f64 = 82.0;

/// Travel of the "D" taper: an audio pot turned around, so that the first fifth of the
/// knob goes half way.
fn dist_taper(knob: f64) -> f64 {
    const BASE: f64 = 32.1;
    1.0 - (BASE.powf(1.0 - knob / 10.0) - 1.0) / (BASE - 1.0)
}

/// Travel of a tone pot, which stops a little short of either end. Fitted.
fn mix(knob: f64) -> f64 {
    const END: f64 = 0.0035;
    END + (1.0 - 2.0 * END) * g_taper(knob)
}

/// Fitted. The germanium pair, which lets nothing small through. No real diode has so
/// steep a curve: this one stands for the pair with all that surrounds it.
const CROSSING: Junction = Junction(241e-9, 0.259);

/// Fitted. The silicon diodes around the op-amp and at the end of the clipper.
const CLIPPING: Junction = Junction(583e-12, 1.59);

fn transistors(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), R(2, 7, 1e3), C(7, 0, 47e-6)]);
    parts.extend([C(1, 3, 40e-9), R(3, 4, 33.3e3), R(4, 0, 100e3)]);
    parts.extend([transistor([5, 4, 6], 230.0, false), R(6, 0, 34.1)]);
    parts.extend([R(7, 5, 13.4e3), R(4, 5, 133e3), C(4, 5, 72.5e-12)]);
    let load = (DIST * dist_taper(knobs[3])).max(DIST_END);
    parts.extend([R(5, 8, 61.8), C(8, 9, 10e-6), R(9, 0, load)]);
    parts.extend([C(5, 10, 66.3e-9), R(10, 11, 17.9e3), R(11, 7, 100e3)]);
    parts.extend([transistor([12, 11, 13], 230.0, true), R(13, 7, 267.0)]);
    parts.extend([R(11, 12, 534e3), C(11, 12, 229e-12)]);
    parts.extend([R(12, 0, 7.96e3), R(2, 12, 68e3)]);
}

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    let dist = DIST * (1.0 - dist_taper(knobs[3]));
    parts.extend([Input(1), M5218.part(1, 2, 3)]);
    parts.extend([R(2, 3, 340e3), C(2, 3, 32.1e-12), CLIPPING.part(2, 3)]);
    parts.push(CLIPPING.twice().part(3, 2));
    parts.extend([C(2, 4, 38.4e-9), R(4, 0, 24.5e3 + dist)]);
}

fn clipper(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(7, 4.5), C(1, 2, 41.6e-9), R(2, 3, 29.9e3)]);
    parts.extend(CROSSING.pair(3, 4));
    parts.push(R(4, 5, 29.9e3));
    parts.extend(CLIPPING.pair(5, 0));
    parts.extend([C(5, 0, 351e-12), C(5, 6, 1e-6), R(6, 7, 68e3)]);
}

fn equalizer(knobs: &[f64], parts: &mut Vec<Part>) {
    let gyrator = |node, next| Gyrator {
        node,
        next,
        reference: 2,
        chip: M5218,
    };
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 3.3e3), M5218.part(3, 4, 5)]);
    parts.extend([R(4, 5, 3.3e3), C(4, 5, 457e-12)]);
    parts.extend(pot(4, 8, 3, 10e3, mix(knobs[1])));
    parts.extend(gyrator(8, 10).parts(1.69e-6, 300.0, 85.9e-9, 75e3));
    parts.extend(pot(4, 9, 3, 10e3, mix(knobs[2])));
    parts.extend(gyrator(9, 13).parts(184e-9, 257.0, 7.06e-9, 88.9e3));
    parts.extend(gyrator(9, 16).parts(131e-9, 254.0, 4.63e-9, 104e3));
    parts.extend([C(5, 6, 10e-6), R(6, 19, 10e3)]);
    parts.extend(pot(19, 7, 0, 10e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, gain_around};
    use super::*;

    /// The diagram's parts give 24 and 21 dB for the transistors and 15 dB for the
    /// op-amp. The fitted ones make less of it before the germanium diodes.
    #[test]
    fn the_stages_have_about_the_published_gain() {
        let [first, second, ..] = SCHEMATIC.stages else {
            panic!("too few stages")
        };
        let transistors = gain(first, &[5.0; 4], 1000.0);
        assert!((28.0..32.0).contains(&transistors), "{transistors}");
        let loudest = gain_around(4.5, second, &[5.0, 5.0, 5.0, 10.0], 1000.0);
        assert!((18.0..26.0).contains(&loudest), "{loudest}");
    }

    /// What the parts of the three resonances give for their frequencies.
    #[test]
    fn the_color_mix_raises_three_bands() {
        let equalizer = &SCHEMATIC.stages[3];
        let at = |low, high, hz| gain_around(4.5, equalizer, &[10.0, low, high, 5.0], hz);
        // The level pot loads the output by half.
        let raised = |low, high, hz| at(low, high, hz) + 6.0;
        // The G taper has its middle a little below 5.
        assert!((raised(4.9, 4.9, 1000.0)).abs() < 0.3);
        assert!((18.0..21.0).contains(&raised(10.0, 4.9, 87.0)));
        for hz in [960.0, 1278.0] {
            assert!((20.0..23.0).contains(&raised(4.9, 10.0, hz)), "{hz}");
        }
    }
}
