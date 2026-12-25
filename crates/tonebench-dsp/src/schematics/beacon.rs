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
//! OC44 is left out.
//!
//! The input is only about 12 kilohms, which a guitar's pickup cannot drive freely:
//! its coil holds back more the higher the note. The article names this as what
//! smooths the highs, and warns that the pedal sounds bright and thin behind a buffer.
//! An audio interface is such a buffer, so a typical pickup is put back in front, as
//! in the fuzz pedals. With the input capacitor it makes a broad hump around 1.4 kHz
//! out of what would be a shelf. Cable and volume knob are left out.
//!
//! The original's volume pot is the 10k that the transistor works into, so it
//! carries a direct voltage and scratches when it is turned. Here the 10k stays as it
//! is, and the load behind the output capacitor is divided instead. That sounds the
//! same without the scratching.

use super::pickup;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, audio, pot};
use crate::part::Node;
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
    create: |rate| live::play_finely(&SCHEMATIC, rate, &[0]),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[Stage {
        parts: booster,
        output: 7,
    }],
    gain: 0.859,
};

fn booster(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend(pickup(1, 8, 9));
    behind_buffer(9, knobs, parts);
}

/// The pedal alone, fed at this node.
fn behind_buffer(from: Node, knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, -9.0)]);
    parts.extend([C(from, 3, 5e-9), R(3, 2, 470e3), R(3, 0, 68e3)]);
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
    use super::super::testing::{gain, rest, worst_alias};
    use super::*;
    use crate::measure::boost;

    #[test]
    fn the_collector_rests_at_the_recommended_two_volts() {
        let volts = rest(&SCHEMATIC.stages[0], &[10.0], 4) + 9.0;
        assert!((1.9..2.1).contains(&volts), "{volts}");
    }

    /// 38 dB well above the corner, which is at 2.6 kHz, from an ideal source.
    #[test]
    fn it_has_the_published_gain_and_corner() {
        let stage = Stage {
            parts: |knobs, parts| behind_buffer(1, knobs, parts),
            output: 7,
        };
        let [low, corner, high] =
            [260.0, 2600.0, 20_000.0].map(|hz| gain(&stage, &[10.0], hz));
        assert!((high - 38.0).abs() < 1.0, "{high}");
        assert!((high - corner - 3.0).abs() < 1.0, "{corner}");
        assert!((high - low - 20.0).abs() < 1.5, "{low}");
    }

    /// The coil and the input capacitor resonate at 1 / (2 pi sqrt(2.5 H * 5 nF)), or
    /// 1.42 kHz, damped by the pickup's 6 kilohms and the input's 12.
    #[test]
    fn the_input_loads_the_pickup() {
        let [low, peak, high, top] =
            [500.0, 1420.0, 5000.0, 10_000.0].map(|hz| gain(&SCHEMATIC.stages[0], &[10.0], hz));
        println!("{low:.1}, {peak:.1}, {high:.1}, {top:.1} dB");
        // A third of 38 dB's voltage gain is lost in the pickup.
        assert!((peak - 34.3).abs() < 1.0, "{peak}");
        assert!((10.0..14.0).contains(&(peak - low)), "{low}");
        assert!((11.0..15.0).contains(&(peak - high)), "{high}");
        assert!((17.0..21.0).contains(&(peak - top)), "{top}");
    }

    #[test]
    fn the_upper_part_of_the_knob_pushes_an_amp() {
        let [default, up, most] = [6.0, 8.0, 10.0].map(|knob| boost("beacon", &[("boost", knob)]));
        assert!(up - default > 6.0, "{up}");
        assert!(most - default > 14.0, "{most}");
    }

    #[test]
    fn high_notes_do_not_alias() {
        let level = worst_alias("beacon", &[]);
        assert!(level < -75.0, "{level} dB");
    }
}
