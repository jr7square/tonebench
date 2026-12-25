//! Treble boost after the Dallas Rangemaster of 1965.
//!
//! One germanium transistor, which a small capacitor keeps the low notes from. It
//! rests far from the middle of its range, so one side of the wave is rounded off
//! long before the other.
//!
//! Source: the ElectroSmash analysis of the Dallas Rangemaster
//! (<https://www.electrosmash.com/posts/dallas-rangemaster-analysis/>, read in
//! December 2026). Ground is the positive pole of the battery, as at its jacks. The
//! current gain of 100 and the load of 1M are the ones that the article reckons
//! with. The saturation current is not published; this one lets the collector rest
//! 2 V from the supply, which the article calls the best bias. The leakage of the
//! OC44 is left out, and so is what a pickup does with the low input impedance: the
//! input is an ideal source here.
//!
//! The original's volume pot is the 10k that the transistor works into, so it
//! carries a direct voltage and scratches when it is turned. Here the 10k stays as it
//! is, and the load behind the output capacitor is divided instead. That sounds the
//! same without the scratching.

use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Part::{self, Capacitor as C, Input, Resistor as R, Supply, Transistor};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("boost", "Boost", 6.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "beacon",
    name: "Beacon",
    kind: Kind::Boost,
    about: "One germanium transistor that lifts the treble and leaves the bass behind. \
            Makes a dark, breaking-up amp cut through and sing.",
    inspired_by: Some("Dallas Rangemaster (1965)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: booster,
        output: 7,
    }],
    gain: 1.528,
};

fn booster(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, -9.0)]);
    parts.extend([C(1, 3, 5e-9), R(3, 2, 470e3), R(3, 0, 68e3)]);
    parts.push(Transistor {
        collector: 4,
        base: 3,
        emitter: 5,
        saturation: 3e-8,
        forward: 100.0,
        reverse: 4.0,
        pnp: true,
    });
    parts.extend([R(5, 0, 3.9e3), C(5, 0, 47e-6)]);
    parts.extend([R(4, 2, 10e3), C(4, 6, 10e-9)]);
    parts.extend(pot(6, 7, 0, 1e6, audio(knobs[0])));
}

#[cfg(test)]
mod tests {
    use super::super::testing::{gain, rest};
    use super::*;

    #[test]
    fn the_collector_rests_at_the_recommended_two_volts() {
        let volts = rest(&SCHEMATIC.stages[0], &[10.0], 4) + 9.0;
        assert!((1.9..2.1).contains(&volts), "{volts}");
    }

    /// 38 dB well above the corner, which is at 2.6 kHz.
    #[test]
    fn it_has_the_published_gain_and_corner() {
        let [low, corner, high] =
            [260.0, 2600.0, 20_000.0].map(|hz| gain(&SCHEMATIC.stages[0], &[10.0], hz));
        assert!((high - 38.0).abs() < 1.0, "{high}");
        assert!((high - corner - 3.0).abs() < 1.0, "{corner}");
        assert!((high - low - 20.0).abs() < 1.5, "{low}");
    }
}
