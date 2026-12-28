//! Overdrive after the Boss BD-2 Blues Driver of 1995.
//!
//! Two amplifiers of three transistors each, both turned up by the same knob, with a
//! fixed tone stack like that of a valve amp and four diodes between them. A resonance
//! behind the volume control adds bass, broadly around 130 Hz.
//!
//! Sources, read in December 2026: the maker's schematic at Experimentalists Anonymous
//! (<http://www.experimentalistsanonymous.com/diy/Schematics/Distortion%20Boost%20and%20Overdrive/BOSS%20BD-2.gif>)
//! and the analysis at Analog Is Not Dead
//! (<http://analogisnotdead.com/article25/circuit-analysis-the-boss-bd2>), which was
//! used wherever the print of the former is hard to read. Its 5.6 nF in the resonance
//! are the 56 nF of the maker's schematic here, which readers there found in their
//! pedals.
//!
//! The amplifiers are played as op-amps with the gain, bandwidth, slew rate and
//! one-way output of the transistors. A test compares them with the transistors: from
//! quiet notes to hard clipping they stay within 7 %. The rest is as in the schematic.
//!
//! The travel of the gain knob, the losses of the resonance and the last capacitor follow
//! recordings of a real pedal: the pOD-set (<https://zenodo.org/records/15389653>, Dal Rì, Stefani,
//! Turchet and Conci, DAFx 2025).
//!
//! The data of the transistors is not in either source. The junction FETs are assumed to have
//! the 15 mS at 3 mA typical of a 2SK184, and those of the PNP transistors are usual
//! ones. Left out are the electronic switches, the output follower and the two diodes
//! that protect the last op-amp, which only conduct when it is overloaded. The supply
//! of 8 V and the bias of 4 V are fixed.

use super::{Chip, Junction, M5218, SILICON};
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{
    self, Capacitor as C, Inductor, Input, SaturatedJfet, Resistor as R, Supply,
};
use crate::part::Node;
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 3] = [
    knob("gain", "Gain", 5.0),
    knob("tone", "Tone", 5.0),
    knob("level", "Level", 5.5),
];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "meridian",
    name: "Meridian",
    kind: Kind::Overdrive,
    about: "Lively and bright, it cleans up under light hands and barks when hit hard. \
            Turned up it gets close to fuzz.",
    inspired_by: Some("Boss BD-2 Blues Driver (1995)"),
    params: &PARAMS,
    create: |rate| live::play_finely(&SCHEMATIC, rate, &[2]),
};

// The gates of the FETs draw no current, so the circuit may be cut there as well.
pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: buffer,
            output: 6,
        },
        Stage {
            parts: first,
            output: 13,
        },
        Stage {
            parts: second,
            output: 14,
        },
        Stage {
            parts: resonance,
            output: 3,
        },
    ],
    gain: 1.0,
};

const SUPPLY: f64 = 8.0;
const BIAS: f64 = 4.0;

fn fet(drain: Node, gate: Node, source: Node) -> Part {
    SaturatedJfet {
        drain,
        gate,
        source,
        beta: 0.01875,
        pinch: -0.4,
    }
}

fn buffer(_knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS), Supply(3, SUPPLY), R(1, 4, 10e3)]);
    parts.extend([C(4, 5, 47e-9), R(5, 2, 1e6), fet(3, 5, 7), R(7, 0, 10e3)]);
    parts.extend([C(7, 6, 100e-9), R(6, 2, 220e3)]);
}

/// One of the amplifiers of three transistors: two FETs whose difference drives a PNP
/// transistor, which pulls its output up against a resistor.
struct Amplifier {
    /// What it plays as.
    chip: Chip,
    /// How much it amplifies without feedback.
    open: f64,
    /// From the inverting input towards ground.
    ohms: f64,
    farads: f64,
    /// Around the output transistor, and around the whole.
    steady: f64,
}

/// The transconductance of the pair is 2.75 mS, which the steadying capacitor turns
/// into bandwidth, and 0.27 mA can discharge it while the other direction is faster.
/// The output reaches from ground to where the transistor saturates.
const FIRST: Amplifier = Amplifier {
    chip: Chip {
        bandwidth: 9.3e6,
        slew: 8e6,
        reach: [0.0, 8.63],
    },
    open: 700.0,
    ohms: 1.5e3,
    farads: 150e-9,
    steady: 47e-12,
};

const SECOND: Amplifier = Amplifier {
    chip: Chip {
        bandwidth: 4.4e6,
        slew: 4e6,
        reach: [0.0, 8.63],
    },
    open: 500.0,
    ohms: 2.2e3,
    farads: 1e-6,
    steady: 100e-12,
};

impl Amplifier {
    /// From node 1 to node 9, with `feedback` ohms between output and input.
    fn parts(&self, feedback: f64, parts: &mut Vec<Part>) {
        parts.extend([Input(1), Supply(2, BIAS), self.chip.part(1, 7, 3)]);
        // Its transistor can only pull up. Down it goes as far as the resistor pulls.
        parts.extend([ONE_WAY.part(3, 9), R(9, 0, 2.2e3)]);
        // An op-amp has too much gain without feedback. More feedback, by as much as
        // the real one lacks, makes up for that.
        parts.extend([R(7, 9, feedback), C(7, 5, self.farads / self.open)]);
        parts.push(R(5, 9, self.open * self.ohms));
        parts.extend([C(7, 9, self.steady), R(7, 8, self.ohms), C(8, 0, self.farads)]);
    }
}

/// The base of a transistor, whose voltage the op-amp in front of it makes up for.
const ONE_WAY: Junction = Junction(1e-14, 1.0);

/// Travel of the gain pot: the usual 15 % half way up, which recordings of a BD-2 bear
/// out.
fn gain_taper(knob: f64) -> f64 {
    const BASE: f64 = 32.1;
    (BASE.powf(knob / 10.0) - 1.0) / (BASE - 1.0)
}

fn first(knobs: &[f64], parts: &mut Vec<Part>) {
    let gain = 22e3 + 250e3 * gain_taper(knobs[0]);
    FIRST.parts(gain, parts);
    parts.extend([C(9, 10, 220e-12), R(10, 4, 330e3)]);
    parts.extend([R(9, 11, 100e3), C(11, 4, 100e-9), C(11, 12, 47e-9)]);
    parts.extend([R(4, 12, 1e6), R(12, 0, 15e3)]);
    parts.extend(SILICON.twice().pair(4, 0));
    parts.extend([C(4, 13, 2.2e-9), R(13, 2, 1e6)]);
}

fn second(knobs: &[f64], parts: &mut Vec<Part>) {
    let gain = 33e3 + 250e3 * gain_taper(knobs[0]);
    SECOND.parts(gain, parts);
    parts.extend([R(9, 10, 5.6e3), C(9, 10, 5.6e-9), C(10, 0, 5.6e-9)]);
    parts.push(C(10, 11, 18e-9));
    parts.extend(pot(11, 4, 12, 10e3, knobs[1] / 10.0));
    parts.push(C(12, 0, 18e-9));
    parts.extend(pot(4, 13, 0, 100e3, audio(knobs[2])));
    parts.extend([C(13, 14, 47e-9), R(14, 2, 470e3)]);
}

fn resonance(_knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, BIAS)]);
    parts.extend([M5218.part(1, 4, 5), R(4, 5, 6.8e3), C(4, 5, 2.2e-9)]);
    // A transistor, 56 nF, 470 k and 1.2 k act like a coil with its resistances. For a
    // perfect follower the coil would be `ideal` with 469 k across it. The real one
    // loses more: these are fitted to recordings of a BD-2.
    let ideal = (470e3 - 1.2e3) * 1.2e3 * 56e-9;
    parts.extend([C(4, 6, 56e-9), R(6, 7, 1.2e3), R(7, 2, 88e3)]);
    parts.push(Inductor(7, 2, 0.89 * ideal));
    // Into the output stage. 10 uF in the schematic. The smaller one gives a corner of 8 Hz
    // and stands for the coupling capacitors of the switches and the follower, which are
    // left out. One recorded BD-2 asks for 20 Hz here and another for less than 8.
    parts.extend([C(5, 3, 0.2e-6), R(3, 0, 100e3)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain_within;
    use super::*;
    use crate::circuit::Circuit;

    /// As high and as broad as in the recordings, and nothing far away from it.
    #[test]
    fn the_resonance_lifts_the_bass() {
        let level = |hz| gain_within(&SCHEMATIC, 3, &[5.0; 3], hz);
        let peak = level(130.0);
        assert!((5.5..7.0).contains(&peak), "{peak}");
        assert!(level(60.0) < peak - 2.0 && level(260.0) < peak - 2.0);
        assert!(level(2000.0).abs() < 1.5);
    }

    /// The amplifier as it is in the schematic.
    fn transistors(amplifier: &Amplifier, feedback: f64, parts: &mut Vec<Part>) {
        parts.extend([Input(1), Supply(2, BIAS), Supply(3, SUPPLY)]);
        parts.extend([R(3, 5, 2.2e3), fet(5, 1, 6), fet(3, 7, 6), R(6, 0, 4.7e3)]);
        parts.push(Part::Transistor {
            collector: 9,
            base: 5,
            emitter: 3,
            saturation: 1e-14,
            forward: 300.0,
            reverse: 4.0,
            pnp: true,
        });
        parts.extend([R(9, 0, 2.2e3), C(5, 9, amplifier.steady)]);
        parts.extend([R(7, 9, feedback), C(7, 9, amplifier.steady)]);
        parts.extend([R(7, 8, amplifier.ohms), C(8, 0, amplifier.farads)]);
    }

    /// From quiet notes to hard clipping.
    #[test]
    fn the_amplifiers_play_like_their_transistors() {
        const RATE: f64 = 384e3;
        for (amplifier, load) in [(&FIRST, 100e3), (&SECOND, 5.6e3)] {
            for feedback in [30e3, 60e3, 270e3] {
                for volts in [0.003, 0.03, 0.3] {
                    let mut circuits = [true, false].map(|played| {
                        let mut parts = Vec::new();
                        if played {
                            amplifier.parts(feedback, &mut parts);
                        } else {
                            transistors(amplifier, feedback, &mut parts);
                        }
                        // What follows is a load, mostly for alternating current.
                        parts.extend([C(9, 10, 1e-6), R(10, 0, load)]);
                        let circuit = Circuit::with_input(&parts, RATE, BIAS);
                        let rest = circuit.voltage(9);
                        (circuit, rest)
                    });
                    let (mut apart, mut all) = (0.0, 0.0);
                    for n in 0..20_000 {
                        let t = f64::from(n) / RATE * std::f64::consts::TAU;
                        let x = volts * ((220.0 * t).sin() + 0.5 * (1730.0 * t).sin());
                        let [a, b] = circuits.each_mut();
                        let [a, b] = [a, b].map(|(c, rest)| c.tick(BIAS + x, 9) - *rest);
                        apart += (a - b).powi(2);
                        all += b * b;
                    }
                    let error = (apart / all).sqrt();
                    assert!(error < 0.07, "{feedback} {volts}: {error}");
                }
            }
        }
    }
}
