//! Untamed fuzz after the Z.Vex Fuzz Factory of 1995.
//!
//! A silicon stage drives two germanium transistors in a loop. Every resistor that
//! a sensible design would fix is a knob here, down to the supply voltage.
//!
//! Source: the schematic and parts list of the clone by Musikding
//! (<https://www.musikding.de/docs/musikding/factory/factoryschalt.pdf>, read in
//! December 2026).
//!
//! It asks for AC122 or AC128 with gains of 60 to 90 and 110 to 140. Here they are
//! the two of Honeycomb, from ElectroSmash's models; how much real ones leak
//! differs so much that no two pedals behave alike. Left out: the lamp, the diode
//! against wrong polarity and the capacitor across the battery.

use super::{Bipolar, pickup};
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 5] = [
    knob("volume", "Volume", 3.25),
    knob("gate", "Gate", 5.0),
    knob("comp", "Comp", 5.0),
    knob("drive", "Drive", 7.0),
    knob("stab", "Stab", 10.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "reef",
    name: "Reef",
    kind: Kind::Fuzz,
    about: "Five knobs that fight each other, from tight gated fuzz to spitting, \
            velcro-like chaos. Turn Stab down and it squeals by itself, loudly.",
    inspired_by: Some("Z.Vex Fuzz Factory (1995)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 13,
        },
    ],
    gain: 0.367,
};

/// The 2N3904, after the LTspice library
/// (<https://github.com/evenator/LTSpice-Libraries>).
const FIRST: Bipolar = Bipolar {
    saturation: 1e-14,
    forward: 300.0,
    reverse: 4.0,
    pnp: false,
};
const SECOND: Bipolar = Bipolar {
    saturation: 85.8e-9,
    forward: 85.0,
    reverse: 20.0,
    pnp: true,
};
const THIRD: Bipolar = Bipolar {
    saturation: 120.8e-9,
    forward: 120.0,
    ..SECOND
};
/// Between collector and base, as in Honeycomb.
const JUNCTION: f64 = 100e-12;

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    let [volume, gate, comp, drive, stab] = [0, 1, 2, 3, 4].map(|i| knobs[i] / 10.0);
    parts.extend([Input(1), Supply(2, 9.0)]);
    parts.push(R(2, 3, 5e3 * (1.0 - stab) + 1.0));
    parts.extend(pickup(1, 14, 15));
    parts.extend([C(15, 5, 10e-6), FIRST.part(4, 5, 0), C(4, 5, 4e-12)]);
    parts.extend([R(4, 5, 220e3), R(3, 4, 10e3), C(4, 6, 100e-9)]);
    parts.extend([SECOND.part(7, 6, 3), C(7, 6, JUNCTION), R(6, 8, 47e3)]);
    parts.push(R(7, 0, 470.0 + 10e3 * (1.0 - gate)));
    parts.extend([THIRD.part(9, 7, 8), C(9, 7, JUNCTION)]);
    parts.extend(pot(8, 10, 3, 10e3, drive));
    parts.extend([C(10, 3, 10e-6), R(8, 3, 10e3 * (1.0 - comp) + 1.0)]);
    parts.push(R(9, 11, 5.1e3));
    parts.extend(pot(11, 12, 0, 5e3, volume));
    parts.extend([C(12, 13, 10e-6), R(13, 0, 220e3)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::rest;
    use super::*;

    /// By hand: the current through 10k, over the gain of 300, flows through 220k to the
    /// base at 0.65 V, so the collector is at 1.2 V. We found no measured voltages.
    #[test]
    fn the_first_transistor_holds_itself_at_rest() {
        let volts = rest(&SCHEMATIC.stages[0], &[5.0, 5.0, 5.0, 7.0, 10.0], 4);
        assert!((1.1..1.35).contains(&volts), "{volts}");
    }
}
