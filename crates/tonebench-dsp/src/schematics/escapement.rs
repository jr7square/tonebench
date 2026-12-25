//! Hard-clipping overdrive after the Fulltone OCD of 2004.
//!
//! An op-amp amplifies up to 450 times into diodes that clip one half of the wave
//! earlier than the other: the diodes within two field-effect transistors, one of
//! them with a germanium diode in series. A second op-amp makes up the level.
//!
//! Sources, read in December 2026: the schematic by Stratotrasto and the verified
//! layout of the third revision by Harald Sabro Bolstad, which agree
//! (<https://revolutiondeux.blogspot.com/2008/07/fullclone-vlod-fulltone-ocd-by.html>).
//! The input capacitor and the switch are as in the layout, and the coupling
//! capacitor behind the second op-amp is as in the schematic.
//!
//! The transistors never open their channels here, for which they need 2.1 V: their
//! own diodes hold the signal well below. So only those are played. Their curve goes
//! through 0.88 V at 115 mA, which the data sheet of the 2N7000 gives, with an
//! assumed ideality factor. The bias, held by large capacitors, is a fixed voltage.

use super::{GERMANIUM, Junction, TL072};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec, Taper};

static PARAMS: [ParamSpec; 4] = [
    knob("drive", "Drive", 5.0),
    knob("tone", "Tone", 5.0),
    knob("volume", "Volume", 5.0),
    ParamSpec {
        id: "high_peak",
        name: "High Peak",
        unit: "",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        taper: Taper::Linear,
    },
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "escapement",
    name: "Escapement",
    kind: Kind::Overdrive,
    about: "Tight, punchy drive that answers to the pick and goes from edge of breakup \
            to thick crunch. High Peak adds level and bite.",
    inspired_by: Some("Fulltone OCD (2004)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: amplifier,
            output: 6,
        },
        Stage {
            parts: clipper,
            output: 6,
        },
        Stage {
            parts: tone,
            output: 5,
        },
    ],
    gain: 0.334,
};

/// The diode between source and drain of a 2N7000.
const BODY: Junction = Junction(4.9e-13, 1.3);

/// The same in series with a germanium diode: for all currents that matter one diode
/// with both voltages, whose saturation current is the geometric mean, because the
/// ideality factors are equal.
const BODY_AND_GERMANIUM: Junction = Junction(2.1e-10, BODY.1 + GERMANIUM.1);

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 22e-9), R(3, 4, 10e3)]);
    parts.extend([R(4, 2, 470e3), TL072.part(4, 5, 6)]);
    parts.extend([R(5, 6, 18e3 + 1e6 * audio(knobs[0])), C(5, 6, 220e-12)]);
    parts.extend([R(5, 7, 2.2e3), C(7, 0, 68e-9)]);
}

fn clipper(_knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 10e3), C(3, 2, 1e-9)]);
    parts.push(BODY.part(2, 3));
    parts.push(BODY_AND_GERMANIUM.part(3, 2));
    parts.extend([TL072.part(3, 5, 6), R(5, 6, 150e3), C(5, 6, 220e-12)]);
    parts.extend([R(5, 4, 39e3), C(4, 0, 100e-9)]);
}

fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 1e-6), R(2, 3, 33e3)]);
    // The switch puts a second resistor next to the first.
    parts.push(R(2, 3, 22e3 / knobs[3].max(1e-6)));
    parts.extend([C(3, 4, 47e-9), R(4, 0, 1.0 + 10e3 * knobs[1] / 10.0)]);
    parts.extend(pot(3, 5, 0, 500e3, knobs[2] / 10.0));
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;
    use crate::circuit::Circuit;

    /// What the resistors of the schematic make with perfect op-amps, less what the
    /// capacitors and the op-amp's bandwidth take off.
    #[test]
    fn the_op_amps_have_the_gain_of_the_schematic() {
        let least = gain_within(&SCHEMATIC, 0, &[0.0, 5.0, 5.0, 1.0], 5000.0);
        assert!((least - 19.0).abs() < 0.5, "{least}");
        let makeup = gain_within(&SCHEMATIC, 1, &[5.0; 4], 500.0);
        assert!((makeup - 13.6).abs() < 0.5, "{makeup}");
    }

    #[test]
    fn it_clips_one_half_of_the_wave_earlier() {
        let mut parts = Vec::new();
        clipper(&[], &mut parts);
        let clamped = |volts| Circuit::with_input(&parts, 48e3, volts).voltage(3) - 4.5;
        let (above, below) = (clamped(8.0), clamped(1.0));
        assert!((0.8..1.1).contains(&above), "{above}");
        assert!((-0.75..-0.6).contains(&below), "{below}");
    }
}
