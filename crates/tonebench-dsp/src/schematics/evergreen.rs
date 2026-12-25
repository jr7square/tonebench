//! Overdrive after the Nobels ODR-1 of 1993.
//!
//! Diodes clip softly in the feedback of the first op-amp and a little harder behind
//! it. The spectrum control then turns bass-heavy and dark into bright, with a
//! resonance in the upper middle that a transistor makes in place of a coil.
//!
//! Source: the documentation of Aion FX's Andromeda, a recreation of the ODR-1
//! (<https://aionfx.com/app/files/docs/andromeda_documentation.pdf>, read in December
//! 2026), without its additions: the bass control is at its end and the clipping
//! diodes are single, both of which it calls stock. The input transistor is not
//! fully published. It only follows the signal, and is assumed to be a typical
//! BC264D. The op-amp that follows the level control with a gain of one is left out,
//! and the bias is a fixed voltage. Two coupling capacitors of 2.2 uF are left out
//! too: they join points that rest at that same voltage, and only act below 6 Hz.

use super::{JRC4558, SILICON};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{
    self, Capacitor as C, Inductor, Input, Resistor as R, SaturatedJfet, Supply,
};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("drive", "Drive", 5.0),
    knob("spectrum", "Spectrum", 5.0),
    knob("level", "Level", 6.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "evergreen",
    name: "Evergreen",
    kind: Kind::Overdrive,
    about: "Natural, amp-like drive with deep lows and an even middle. \
            Spectrum moves from dark and round to open and present.",
    inspired_by: Some("Nobels ODR-1 (1993)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: clipper,
            output: 8,
        },
        Stage {
            parts: spectrum,
            output: 9,
        },
        Stage {
            parts: output,
            output: 10,
        },
    ],
    gain: 1.233,
};

/// Behind the diode against wrong polarity, and half of it.
const SUPPLY: f64 = 8.8;
const BIAS: f64 = 4.4;

fn clipper(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS), Supply(3, SUPPLY)]);
    parts.extend([R(1, 4, 33e3), R(4, 0, 1e6)]);
    parts.push(SaturatedJfet {
        drain: 3,
        gate: 4,
        source: 5,
        // 9 mA at zero gate voltage.
        beta: 1.44e-3,
        pinch: -2.5,
    });
    parts.extend([R(5, 0, 3.3e3), C(5, 11, 68e-9), R(11, 6, 2.7e3)]);
    parts.extend([C(6, 0, 22e-9), R(6, 2, 10e3), JRC4558.part(6, 7, 8)]);
    parts.extend([R(7, 8, 1.8e3 + 250e3 * audio(knobs[0])), C(7, 8, 120e-12)]);
    parts.extend(SILICON.pair(7, 8));
    parts.extend([R(7, 9, 820.0), C(9, 0, 82e-9)]);
    parts.extend([R(7, 10, 1.5e3), C(10, 0, 2.2e-6)]);
}

fn spectrum(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS)]);
    parts.extend([R(1, 5, 12e3), C(5, 0, 2.7e-9)]);
    parts.extend(SILICON.pair(5, 2));
    parts.extend([R(5, 6, 39e3), C(6, 7, 82e-9), C(7, 0, 1e-9)]);
    parts.extend([R(7, 0, 12e3), R(6, 8, 10e3), R(8, 2, 43e3)]);
    parts.extend([JRC4558.part(8, 10, 9), R(10, 2, 10e3)]);
    parts.extend([R(10, 9, 20e3), C(10, 9, 560e-12)]);
    // From the wiper a resonance leads to ground: it takes from the signal at one end
    // of the pot, and from the feedback at the other.
    parts.extend([R(8, 11, 5.1e3), C(8, 11, 22e-9), R(10, 12, 1.2e3)]);
    parts.extend(pot(12, 13, 11, 25e3, knobs[1] / 10.0));
    parts.extend([C(13, 0, 27e-9), C(13, 14, 100e-9)]);
    // A transistor, 8.2 nF, 150 k and 2.2 k act like a coil with its resistances, for a
    // perfect follower exactly like this one.
    let across = 150e3 - 2.2e3;
    parts.extend([R(14, 3, 2.2e3), R(3, 2, across)]);
    parts.push(Inductor(3, 2, across * 2.2e3 * 8.2e-9));
}

/// Travel of the level pot, which is assumed to have the usual 15 % half way up.
fn level(knob: f64) -> f64 {
    (32.0_f64.powf(knob / 10.0) - 1.0) / 31.0
}

fn output(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS), R(1, 3, 4.7e3), C(3, 0, 8.2e-9)]);
    parts.extend([JRC4558.part(3, 4, 5), R(4, 6, 1.2e3), C(6, 0, 1e-6)]);
    parts.extend([R(4, 5, 22e3), C(4, 5, 4.7e-9)]);
    parts.extend([R(4, 7, 5.1e3), C(7, 5, 82e-9)]);
    parts.extend(pot(5, 9, 2, 50e3, level(knobs[2])));
    parts.extend([C(9, 10, 470e-9), R(10, 0, 150e3)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;

    /// "You can pan between a 700 Hz lowpass filter and a 5 KHz high-pass filter". The
    /// coil of 2.7 H and 100 nF also have a resonance near 310 Hz.
    #[test]
    fn spectrum_goes_from_dark_to_bright() {
        let level = |spectrum, hz| gain_within(&SCHEMATIC, 1, &[5.0, spectrum, 5.0], hz);
        assert!(level(0.0, 5000.0) < level(0.0, 700.0) - 12.0);
        assert!(level(10.0, 5000.0) > level(10.0, 700.0) + 4.0);
        assert!(level(10.0, 310.0) > level(0.0, 310.0) + 10.0);
        assert!((level(10.0, 50.0) - level(0.0, 50.0)).abs() < 4.0);
    }

    /// The input and its divider take 4 dB of what the op-amp adds.
    #[test]
    fn drive_covers_the_range_of_the_schematic() {
        let [low, high] = [0.0, 10.0].map(|drive| gain_within(&SCHEMATIC, 0, &[drive, 5.0, 5.0], 500.0));
        assert!((0.5..4.0).contains(&low), "{low}");
        assert!((36.0..46.0).contains(&high), "{high}");
    }
}
