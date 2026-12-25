//! Wah after the Dunlop Cry Baby GCB-95.
//!
//! A coil and a capacitor make one transistor stage ring. A second transistor feeds
//! the far end of the capacitor with as much of the output as the treadle lets
//! through, which makes the capacitor act larger: heel down it is large and the peak
//! low, toe down it is small and the peak high.
//!
//! Source: the ElectroSmash analysis of the Cry Baby GCB-95
//! (<https://www.electrosmash.com/posts/crybaby-gcb-95-analysis/>, read in December
//! 2026), with the input buffer of 1991 and later. The supply is a perfect 9 V. The
//! buffer drives the filter without being loaded by it, which its output of a few ohms
//! into 68k allows. The coil has no resistance of its own, about 15 ohms in reality.
//!
//! Not published there: how much of the pot the treadle turns. The analysis has the peak
//! sweep from 450 Hz to 1.6 kHz with 750 Hz in the middle, and the travel is such that
//! the circuit does this.

use super::transistor;
use crate::drive::knob;
use crate::live::{self, Schematic, Stage, pot};
use crate::part::Part::{self, Capacitor as C, Inductor as L, Input, Resistor as R, Supply};
use crate::{Descriptor, Kind, ParamSpec};

static PARAMS: [ParamSpec; 1] = [knob("pedal", "Pedal", 5.0)];

pub(super) const DESCRIPTOR: Descriptor = Descriptor {
    id: "nautilus",
    name: "Nautilus",
    kind: Kind::Wah,
    about: "The classic vocal wah with its treadle on a knob: a warm growl at the heel, a \
            bright cry at the toe. Leave it parked for a cutting lead tone.",
    inspired_by: Some("Dunlop Cry Baby GCB-95 (1982)"),
    params: &PARAMS,
    create: |rate| live::play(&SCHEMATIC, rate),
};

pub(super) static SCHEMATIC: Schematic = Schematic {
    params: &PARAMS,
    stages: &[
        Stage {
            parts: buffer,
            output: 6,
        },
        Stage {
            parts: filter,
            output: 9,
        },
    ],
    gain: 1.514,
};

/// Two transistors in one case. The analysis reckons with a gain of 5000 for both.
fn buffer(_: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), C(1, 3, 10e-9)]);
    parts.extend([R(3, 0, 2.2e6), C(3, 0, 22e-12), R(3, 4, 1.8e6), R(2, 4, 1e3)]);
    parts.extend([transistor([4, 3, 5], 71.0, false)]);
    parts.extend([transistor([4, 5, 6], 71.0, false), R(6, 0, 10e3)]);
}

/// Share of the output that the pot sends back.
fn travel(pedal: f64) -> f64 {
    let toe = pedal / 10.0;
    (-0.223 - toe * (1.6 + 1.867 * toe)).exp()
}

/// The analysis of the circuit's Vox twin reckons with transistor gains of 400.
fn filter(knobs: &[f64], parts: &mut Vec<Part>) {
    parts.extend([Input(1), Supply(2, 9.0), R(1, 3, 68e3), C(3, 4, 10e-9)]);
    parts.extend([transistor([5, 4, 6], 400.0, false)]);
    parts.extend([R(2, 5, 22e3), R(6, 0, 390.0)]);
    parts.extend([R(4, 7, 1.5e3), L(7, 8, 0.5), R(7, 8, 33e3)]);
    parts.extend([R(5, 8, 470e3), R(8, 0, 82e3), C(8, 0, 4.7e-6)]);
    parts.push(C(5, 9, 220e-9));
    parts.extend(pot(9, 10, 0, 100e3, travel(knobs[0])));
    parts.extend([C(10, 11, 220e-9), R(5, 11, 470e3)]);
    parts.extend([transistor([12, 11, 13], 400.0, false)]);
    parts.extend([R(2, 12, 1e3), R(13, 0, 10e3), C(13, 7, 10e-9)]);
}

#[cfg(test)]
mod tests {
    use super::super::testing::gain;
    use super::*;
    use crate::circuit::Circuit;

    /// The peak's frequency and height, and the level at 100 Hz.
    fn peak(pedal: f64) -> [f32; 3] {
        let at = |hz| gain(&SCHEMATIC.stages[1], &[pedal], hz);
        let steps = (0..48).map(|i| 350.0 * (i as f32 / 18.0).exp2());
        let (hz, top) = steps
            .map(|hz| (hz, at(hz)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap();
        [hz, top, at(100.0)]
    }

    #[test]
    fn the_peak_sweeps_as_published() {
        for (pedal, expected) in [(0.0, 450.0), (5.0, 750.0), (10.0, 1600.0)] {
            let [hz, top, low] = peak(pedal);
            assert!((hz / expected - 1.0).abs() < 0.05, "{pedal}: {hz} Hz");
            // "Up to 18 dB", and the rest attenuated.
            assert!((17.5..22.0).contains(&top) && low < -8.0, "{top}, {low} dB");
        }
    }

    #[test]
    fn it_rests_at_the_published_voltages() {
        for (stage, node, volts) in [
            (0, 4, 8.6),
            (1, 5, 4.9),
            (1, 8, 0.6),
            (1, 6, 0.06),
            (1, 11, 4.3),
        ] {
            let mut parts = Vec::new();
            (SCHEMATIC.stages[stage].parts)(&[5.0], &mut parts);
            let rest = Circuit::new(&parts, 48_000.0).tick(0.0, node);
            assert!((rest - volts).abs() < 0.15, "node {node}: {rest} V");
        }
    }
}
