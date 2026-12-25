//! Three-transistor germanium fuzz after the Sola Sound Tone Bender Professional
//! MkII of 1966.
//!
//! A first transistor that is barely switched on, by nothing but its own leakage,
//! drives a pair that shares one feedback loop.
//!
//! Sources, read in December 2026: the schematic of the original with OC81D
//! transistors at Fuzz Central (<https://fuzzcentral.ssguitar.com/mkII.php>), and
//! the voltages of an original by "Electric Warrior" quoted at
//! <https://vero-p2p.blogspot.com/2022/10/tone-bender-mkii-component-values-table.html>.
//!
//! The gains are those that Fuzz Central recommends. Saturation currents and
//! leakage are not published: they are worked out from the measured voltages with
//! the equations of the model, see [`TRANSISTORS`]. The capacitance of the
//! junctions is assumed to be that of an AC128. Left out: the 50 uF across the
//! battery, which is a fixed voltage here, and the Early effect.

use super::{Bipolar, pickup};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("level", "Level", 6.0),
    knob("attack", "Attack", 7.0),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "nautilus",
    name: "Nautilus",
    kind: Kind::Fuzz,
    about: "Thick, singing germanium fuzz with endless sustain and a vocal midrange. \
            Made for heavy riffs and long lead notes.",
    inspired_by: Some("Sola Sound Tone Bender Professional MkII (1966)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 14,
        },
    ],
    gain: 9.57,
};

/// With 9.67 V, base and collector rest at 0.03 and 9.02 V, 0.08 and 0.17 V, 0.17
/// and 8.44 V, and the last emitter at 0.11 V. The collector resistors tell the
/// currents, 65, 95 and 142 uA, and with the voltage from base to emitter that
/// gives the saturation currents. What the bases need beyond what reaches them
/// through their resistors is the leakage, about 1 uA; for the last one that is
/// assumed.
const TRANSISTORS: [Bipolar; 3] = [
    germanium(20.4e-6, 70.0, 0.94e-6),
    germanium(4.3e-6, 70.0, 1.0e-6),
    germanium(14e-6, 100.0, 1.0e-6),
];

const fn germanium(saturation: f64, forward: f64, leakage: f64) -> Bipolar {
    Bipolar {
        saturation,
        forward,
        reverse: saturation / leakage,
        pnp: true,
    }
}

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    let [first, second, third] = TRANSISTORS;
    parts.extend([Input(1), Supply(2, -9.0)]);
    parts.extend(pickup(1, 3, 4));
    parts.extend([C(4, 0, 10e-9), C(4, 5, 5e-6), R(5, 0, 100e3)]);
    parts.extend([first.part(6, 5, 0), C(6, 5, 100e-12), R(2, 6, 10e3)]);
    parts.extend([C(6, 7, 100e-9), R(7, 10, 100e3)]);
    parts.extend([second.part(8, 7, 0), C(8, 7, 100e-12), R(2, 8, 100e3)]);
    parts.extend([third.part(9, 8, 10), C(9, 8, 100e-12)]);
    parts.extend([R(9, 11, 8.2e3), R(11, 2, 470.0)]);
    parts.extend(pot(10, 12, 0, 1e3, knobs[1] / 10.0));
    parts.push(C(12, 0, 5e-6));
    parts.push(C(11, 13, 10e-9));
    parts.extend(pot(13, 14, 0, 100e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::resting;
    use super::*;

    #[test]
    fn rests_where_the_original_was_measured() {
        let circuit = resting(&SCHEMATIC.stages[0], &[5.0, 5.0], -9.67);
        for (node, volts, within) in [
            (5, -0.03, 0.01),
            (6, -9.02, 0.1),
            (7, -0.08, 0.01),
            (8, -0.17, 0.02),
            (10, -0.11, 0.02),
            (9, -8.44, 0.3),
        ] {
            let v = circuit.voltage(node);
            println!("node {node}: {v:.3} V, measured {volts}");
            assert!((v - volts).abs() < within, "node {node}: {v} V, not {volts}");
        }
    }
}
