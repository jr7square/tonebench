//! The first fuzz pedal ever sold, after the Maestro FZ-1 Fuzz-Tone of 1962.
//!
//! Three germanium transistors on two small cells: a follower, and two stages that
//! clip one half of the wave each. A tiny capacitor at the output leaves only the
//! edges, which is the rasp.
//!
//! Sources, read in December 2026: G. R. Whitehead's simulation of G. Snoddy's
//! patent, US 3,213,181 (<https://grwhitehead.github.io/us3213181>), which lists the
//! values of the patent, corrects its misprints from what is found in real pedals,
//! and gives G. Willmann's model of the 2N270.
//!
//! The model's figures are taken at 20 degrees C, where the simulation meets the
//! voltages of the patent. Its base loss is a diode here, and its leakage part of the
//! reverse gain. Left out:
//! the Early effect, the resistance of the junctions and high injection. The pot at
//! the output has an assumed audio taper, and so has Attack, whose upper half would do
//! nothing otherwise.

use super::{Bipolar, Junction};
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply};
use crate::drive::knob;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 2] = [
    knob("volume", "Volume", 4.0),
    knob("attack", "Attack", 8.5),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "cicada",
    name: "Cicada",
    kind: Kind::Fuzz,
    about: "Buzzing, brassy sixties rasp that cuts off abruptly at the end of a note. \
            The sound of the very first fuzz records.",
    inspired_by: Some("Maestro FZ-1 Fuzz-Tone (1962)"),
    params: &PARAMS,
    create: |rate| live::play_fuzz(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: circuit,
            output: 12,
        },
    ],
    gain: 2.73,
};

/// The 2N270. The model has 24.3 uA at 25 degrees C, which its temperature
/// coefficients (0.67 eV, exponent 9.32) turn into this at 20.
const TRANSISTOR: Bipolar = Bipolar {
    saturation: 13.3e-6,
    forward: 168.0,
    // The collector's own 0.8 uA of leakage and the 8.35 uA of the model, which are
    // 6.0 at 20 degrees.
    reverse: 13.3 / 6.8,
    pnp: true,
};
/// Lost from base to emitter, 2.57 uA at 25 degrees.
const LOSS: Junction = Junction(1.95e-6, 1.99);
/// 183 pF at 0 V is this much with 3 V across it.
const JUNCTION: f64 = 55e-12;

fn transistor(collector: usize, base: usize, emitter: usize) -> [Part; 3] {
    [
        TRANSISTOR.part(collector, base, emitter),
        LOSS.part(emitter, base),
        C(collector, base, JUNCTION),
    ]
}

fn circuit(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, -3.1)]);
    parts.extend([R(1, 3, 100e3), C(3, 4, 10e-9), R(4, 0, 1e6)]);
    parts.extend(transistor(2, 4, 5));
    parts.extend([R(5, 0, 10e3), C(5, 6, 20e-6), R(6, 2, 470e3)]);
    parts.extend([R(6, 7, 2.2e3), R(7, 0, 22e3)]);
    parts.push(R(7, 0, 50e3 * audio(knobs[1]) + 1.0));
    parts.extend(transistor(8, 6, 0));
    parts.extend([R(8, 2, 1.5e3), C(8, 9, 20e-6), R(9, 0, 10e3)]);
    parts.extend(transistor(10, 9, 0));
    parts.extend([R(10, 2, 10e3), C(10, 11, 3.3e-9), R(11, 0, 56e3)]);
    parts.extend(pot(11, 12, 0, 500e3, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::resting;
    use super::*;

    /// The patent's voltages, and those of the simulation where they differ.
    #[test]
    fn rests_where_the_patent_says() {
        let circuit = resting(&SCHEMATIC.stages[0], &[10.0, 0.0], -3.1);
        for (node, volts, within) in [(4, -1.5, 0.15), (8, -3.0, 0.1), (10, -2.4, 0.2)] {
            let v = circuit.voltage(node);
            println!("node {node}: {v:.3} V, published {volts}");
            assert!((v - volts).abs() < within, "node {node}: {v} V, not {volts}");
        }
    }
}
