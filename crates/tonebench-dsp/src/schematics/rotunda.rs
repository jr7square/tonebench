//! Silicon fuzz after the Dallas Arbiter Fuzz Face of 1969, with BC108C
//! transistors.
//!
//! The same loop of two transistors as in Honeycomb, but silicon has four times the
//! gain and a harder edge.
//!
//! Sources, read in December 2026: the schematic of the NPN silicon version at Fuzz
//! Central (<https://fuzzcentral.ssguitar.com/fuzzface.php>), and for the
//! transistors the figures of the BC547C, the same chip in plastic, in the LTspice
//! library (<https://github.com/evenator/LTSpice-Libraries>, `cmp/standard.bjt`).
//!
//! Left out: base losses at weak currents and the Early effect.

use super::{Bipolar, pickup};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("fuzz", "Fuzz", 7.0),
    knob("volume", "Volume", 4.75),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "rotunda",
    name: "Rotunda",
    kind: Kind::Fuzz,
    about: "Bright, fierce silicon fuzz with a hard edge and lots of sustain. \
            Still cleans up when you turn down the guitar.",
    inspired_by: Some("Dallas Arbiter Fuzz Face, silicon (1969)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 11,
        },
    ],
    gain: 12.5,
};

const TRANSISTOR: Bipolar = Bipolar {
    saturation: 4.68e-14,
    forward: 459.0,
    reverse: 11.6,
    pnp: false,
};
/// Between collector and base, at 0 V.
const JUNCTION: f64 = 4.4e-12;

/// In series with the 20 uF, assumed: a tenth of its reactance at 120 Hz. With an
/// ideal capacitor the Fuzz knob crackles.
const ELECTROLYTIC: f64 = 6.0;

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0)]);
    parts.extend(pickup(1, 3, 4));
    parts.extend([C(4, 5, 2.2e-6), R(5, 8, 100e3)]);
    parts.extend([TRANSISTOR.part(6, 5, 0), C(6, 5, JUNCTION), R(2, 6, 33e3)]);
    parts.extend([TRANSISTOR.part(7, 6, 8), C(7, 6, JUNCTION)]);
    parts.extend([R(7, 9, 8.2e3), R(9, 2, 330.0)]);
    parts.extend(pot(8, 10, 0, 1e3, knobs[0] / 10.0));
    parts.extend([R(10, 13, ELECTROLYTIC), C(13, 0, 20e-6)]);
    parts.push(C(9, 12, 10e-9));
    parts.extend(pot(12, 11, 0, 500e3, audio(knobs[1])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::rest;
    use super::*;

    /// A builder of this circuit with BC108s measures 0.6 V at the first base and 1.1 V at
    /// its collector (<https://forum.pedalpcb.com/threads/twin-face-si-npn-side-odd-q2-voltage.8162/>).
    /// The second transistor hangs on them, so this catches a loop that is wired wrongly.
    #[test]
    fn the_first_transistor_rests_where_a_builder_measures_it() {
        for (node, volts) in [(5, 0.6), (6, 1.1)] {
            let found = rest(&SCHEMATIC.stages[0], &[5.0, 5.0], node);
            assert!((found - volts).abs() < 0.15, "node {node}: {found} V");
        }
    }
}
