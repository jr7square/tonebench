//! Hard-clipping overdrive after the third version of the Fulltone OCD.
//!
//! An op-amp amplifies up to 350 times into the diodes that two field-effect
//! transistors have within them. A second op-amp makes up the level.
//!
//! The circuit is that of version 1.3 as Aion FX documents it for the Titan, read in
//! December 2026 (<https://aionfx.com/app/files/docs/titan_documentation.pdf>). It
//! agrees with the schematic by Stratotrasto
//! (<https://revolutiondeux.blogspot.com/2008/07/fullclone-vlod-fulltone-ocd-by.html>)
//! but for the germanium diode, which other versions have.
//!
//! The values marked "fitted" are not the printed ones. They were found by comparing
//! the model with recordings of one real pedal of version 1.3 (pOD-set,
//! <https://zenodo.org/records/15389653>), taken with the switch at High Peak. The
//! error on guitar playing that was not used for it went from 9.5 to 0.4 %. They stand
//! for the tolerances of the parts and for what the schematic leaves out, so a single
//! one of them need not be what that pedal has inside.
//!
//! The transistors never open their channels here, for which they need 2.1 V: their
//! own diodes hold the signal well below. So only those are played. The bias, held by
//! large capacitors, is a fixed voltage.

use super::{Chip, Junction, TL072};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec, Taper};

static PARAMS: [ParamSpec; 4] = [
    knob("drive", "Drive", 5.0),
    knob("tone", "Tone", 5.0),
    knob("volume", "Volume", 4.5),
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
    inspired_by: Some("Fulltone OCD (version 1.3)"),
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

/// The diode between source and drain of a 2N7000. Fitted; the data sheet's 0.88 V at
/// 115 mA is only a typical value.
const BODY: Junction = Junction(1.76e-12, 1.3);

/// Fitted: how far the first op-amp swings.
const FIRST: Chip = Chip {
    reach: [0.95, 7.4],
    ..TL072
};

fn amplifier(knobs: &[f64], parts: &mut Vec<Part>) {
    // Fitted: 22 nF printed.
    parts.extend([Input(1), Supply(2, 4.5), C(1, 3, 9.5e-9), R(3, 4, 10e3)]);
    parts.extend([R(4, 2, 470e3), FIRST.part(4, 5, 6)]);
    parts.extend([R(5, 6, 18e3 + 1e6 * audio(knobs[0])), C(5, 6, 330e-12)]);
    // Fitted: 2.2 kilohms and 101 nF printed.
    parts.extend([R(5, 7, 2.95e3), C(7, 0, 125e-9)]);
}

fn clipper(_knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 4.5), R(1, 3, 10e3), C(3, 2, 1e-9)]);
    parts.extend(BODY.pair(2, 3));
    // Fitted: 150 kilohms, 330 pF and 100 nF printed.
    parts.extend([TL072.part(3, 5, 6), R(5, 6, 138e3), C(5, 6, 215e-12)]);
    parts.extend([R(5, 4, 39e3), C(4, 0, 90e-9)]);
}

fn tone(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), C(1, 2, 1e-6), R(2, 3, 33e3)]);
    // The switch puts a second resistor next to the first.
    parts.push(R(2, 3, 22e3 / knobs[3].max(1e-6)));
    // Fitted: 47 nF and 10 kilohms printed, and no capacitor straight to ground.
    parts.extend([C(3, 4, 37e-9), R(4, 0, 1.0 + 7.5e3 * knobs[1] / 10.0)]);
    parts.push(C(3, 0, 4.1e-9));
    parts.extend(pot(3, 5, 0, 500e3, knobs[2] / 10.0));
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;
    use crate::circuit::Circuit;

    /// What the resistors make with perfect op-amps, less what the
    /// capacitors and the op-amp's bandwidth take off.
    #[test]
    fn the_op_amps_have_the_gain_of_the_schematic() {
        let least = gain_within(&SCHEMATIC, 0, &[0.0, 5.0, 5.0, 1.0], 5000.0);
        assert!((least - 16.7).abs() < 0.5, "{least}");
        let makeup = gain_within(&SCHEMATIC, 1, &[5.0; 4], 500.0);
        assert!((makeup - 13.0).abs() < 0.5, "{makeup}");
    }

    #[test]
    fn it_clips_both_halves_of_the_wave_alike() {
        let mut parts = Vec::new();
        clipper(&[], &mut parts);
        let clamped = |volts| Circuit::with_input(&parts, 48e3, volts).voltage(3) - 4.5;
        let (above, below) = (clamped(8.0), clamped(1.0));
        assert!((0.6..0.75).contains(&above), "{above}");
        assert!((above + below).abs() < 0.01, "{above} {below}");
    }
}
