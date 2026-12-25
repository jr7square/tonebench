//! Two-transistor fuzz with a hollow middle, after the Shin-ei FY-2 Companion Fuzz
//! of the late 1960s.
//!
//! One transistor drives another, a pot blends the two, and a fixed filter cuts a
//! hole around 1 kHz into the result.
//!
//! Sources, read in December 2026: the schematic and the table of voltages for the
//! FY-2 at General Guitar Gadgets
//! (<https://generalguitargadgets.com/effects-projects/fuzz-tones/shin-ei-companion-fuzz/>).
//!
//! Their added booster is left out, as it was not in the original. The transistors
//! were 2SC536, for which it asks for a low gain; this one follows from the table: 2.7
//! uA through the 2.2 Mohm at the first base make 100 uA at its collector.

use super::{Bipolar, pickup};
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("volume", "Volume", 7.0),
    knob("fuzz", "Fuzz", 7.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "luna",
    name: "Luna",
    kind: Kind::Fuzz,
    about: "Ragged, spluttering fuzz with a hollow middle: deep lows and brittle highs. \
            Great for garage riffs and walls of noise.",
    inspired_by: Some("Shin-ei FY-2 Companion Fuzz (1969)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 15,
        },
    ],
    gain: 14.376,
};

const TRANSISTOR: Bipolar = Bipolar {
    saturation: 1e-14,
    forward: 38.0,
    reverse: 4.0,
    pnp: false,
};

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0)]);
    parts.extend(pickup(1, 3, 4));
    parts.extend([C(4, 5, 47e-9), TRANSISTOR.part(6, 5, 0)]);
    parts.extend([R(5, 6, 2.2e6), C(5, 6, 1e-9), R(6, 2, 22e3)]);
    parts.extend([C(6, 7, 47e-9), TRANSISTOR.part(8, 7, 0)]);
    parts.extend([R(7, 8, 1.2e6), R(8, 9, 47e3)]);
    parts.extend([R(9, 2, 100e3), C(9, 2, 47e-9)]);
    parts.extend([C(6, 10, 2.2e-9), C(8, 11, 3.3e-9)]);
    parts.extend(pot(11, 10, 12, 50e3, knobs[1] / 10.0));
    parts.extend([R(12, 13, 10e3), C(12, 14, 1e-9), R(14, 13, 15e3)]);
    parts.push(C(13, 0, 100e-9));
    parts.extend(pot(14, 15, 0, 50e3, knobs[0] / 10.0));
}

#[cfg(test)]
mod tests {
    use super::super::testing::resting;
    use super::*;

    #[test]
    fn rests_at_the_published_voltages() {
        let circuit = resting(&SCHEMATIC.stages[0], &[5.0, 5.0], 8.8);
        for (node, volts, within) in [(5, 0.6, 0.06), (6, 6.6, 0.4), (7, 0.6, 0.08), (8, 2.0, 0.5)] {
            let v = circuit.voltage(node);
            println!("node {node}: {v:.3} V, published {volts}");
            assert!((v - volts).abs() < within, "node {node}: {v} V, not {volts}");
        }
    }
}
